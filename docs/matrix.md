# The matrix — synthetic scenarios, one entry point, three floors

Status: **floors A and C are live behind the one entry point (swept 2026-09-21).** Floor A
lives in `slepau/talebox/src/fed/tests/matrix.rs` — a module of its own
so `test matrix` can name it — with the mesh builder, the invariants
checker, and the fork / poison-pill / epoch-chasm / firehose /
watcher-lag cells; floor C is the `#[ignore]`d soak at the bottom of the
same file. The conn driver landed beside it
(`slepau/talebox/src/fed/tests/conn_driver.rs`): the real `client::conn`
core against real in-process chunk doors — real websocket upgrade, real
brotli, real token auth, no test seam — with `roaming_journal` and
`watcher_lag`'s socket half as its first cells, both under `test matrix`.
All of floor B is still plans. This doc is the
catalog and the map; it is the sibling of docs/net_testing.md and
docs/app_testing.md and assumes docs/testing.md's doctrine throughout.

The first cells paid on day one — three findings, pinned, decided, and
now **fixed red-first** against the pinned cells:

- **The authorization hole (serious) — RESOLVED.** Any enrolled node
  could sign and push a head for *any other node's* dataset. Now a head's
  signer must be *entitled* to its dataset — the one box the record's
  effective `write` names for it (`Doc::owner_of`), never a name prefix:
  names are opaque and bare (`docs/family.md`), and C0.1 deleted
  `Doc::owner_of_prefix` and the prefix fallback. The record's ownership
  travels into `pool` as plain data (`Doc::owner_maps` →
  `Heads::bind_owners`, applied on every doc delivery beside `enroll`).
  A dataset whose effective `write` names nobody in particular
  (`member`/`root`, a `write` naming several, or no doc yet) keeps
  chapter-2's verify-any-enrolled; channel datasets keep carrier
  verification; a box's *own* snapshot of somebody else's dataset into
  its own store stays legal (chapter-2 replication — every other box
  refuses that head, which is what closes the hole). Pinned in
  `a_head_for_anothers_dataset_is_refused_however_enrolled_the_signer`.
- **The fork silence — RESOLVED.** Beacons now carry a digest of the
  signed doc in force (`SignedDoc::digest`, blake3 of the signing
  payload). Equal epoch + different digest is visibly a fork, and it
  resolves itself: the lower digest wins, the same on every box —
  `fence_by_delivery` has exactly the winner hand its doc over, and
  `Fed::accept` takes a same-epoch replacement exactly when it wins that
  tiebreak (refusing the loser, so resolution converges instead of
  flapping). Logged loud on both sides; a later single-signed epoch still
  heals by ordinary delivery. Pinned in
  `two_roots_signing_the_same_epoch_converge_deterministically`.
- **The ceiling wedge — RESOLVED.** The top half of the sequence space
  is a reserved band (`pool::head::SEQ_CEILING = u64::MAX / 2`): any head
  past it is refused at accept, owner-signed or not, and heads found on
  disk in the band are never believed. That makes a `high.json` in the
  band *provably* corrupt — nothing writes one — so it heals
  deterministically on read: rebuilt from the highest believable head on
  disk, persisted by the next accept, no human in the loop. Healthy-path
  monotonicity and the one-dataset blast radius are unchanged. Pinned in
  `a_poison_head_at_the_ceiling_is_refused_and_a_wedged_high_water_heals`.

The **first blind hunt** (`fed/tests/blind.rs`, authored under the blind
rule) paid three more — all confirmed as bugs, decided, and **fixed
red-first** against the blind cells, which were not weakened:

- **The name off its key (serious) — RESOLVED.** A root-signed doc could
  enroll a key under a node name the key doesn't derive, and it took
  force — routing another node's IDs to it. `Doc::check` now refuses a
  node whose name isn't `Doc::node_name(&node_pk)`, so the promise holds
  at both gates (signing and acceptance both run `check`). Every real
  doc builder (bootstrap, the join ceremony's `redeem_node_invite`)
  already derived names correctly. Pinned in
  `a_doc_naming_a_node_off_its_key_never_takes_force`.
- **The immortal enrollment — RESOLVED.** `Heads::enroll` was additive,
  so a node removed from the doc kept its say forever. Applying a doc
  now goes through `Heads::enroll_exactly`: the enrolled set becomes
  exactly the doc's keys plus the box's own (never dropped — a
  mis-signed doc must not lock a box out of its own history). A removed
  node's fresh heads bounce; its accepted history stands — nothing on
  disk is touched and no high-water moves. And the doc applies through
  **every** door: `Fed::accept` runs the node's enrollment via its
  `on_accept` hook, so a doc taken by the CLI, a ceremony or a test is
  applied exactly like one off the wire. The additive `enroll` remains
  for callers widening trust outside a doc delivery. Pinned in
  `a_node_removed_from_the_doc_loses_its_say_but_its_history_stands`.
- **The undead session — RESOLVED (and the doc silence fixed).** A peer
  removed from the doc kept the fed session its old enrollment opened —
  removal meant nothing until it happened to reconnect. Each session now
  watches doc applications (`Node::doc_applied`) and closes itself when
  the doc in force no longer names its peer (name *and* key). The
  contract was silent here; `docs/family.md` now says it out loud.
  Pinned in `a_peer_removed_from_the_doc_does_not_keep_its_live_session`.

The **second blind hunt** (`blob/tests/blind.rs`, the bytes plane: M2/M3
— claims, holders, tiers, redirects, durability) confirmed thirteen
promises green and caught one:

- **The dropped doc at the door — RESOLVED.** `web::serve` read the doc
  in force only off the *fed node* layer, so a door built without a wire
  (a test's two real doors; a box whose wire failed to open) routed
  against `None` while its blob plane held the very doc — and the
  client-facing 307 to a member holder silently 404'd. Latent in a
  shipped box (serve.rs derives the blob plane *from* the node), but it
  left M3's redirect promise with zero real-HTTP coverage — which is
  exactly how the blind cell found it. The door now falls back to the
  blob plane's doc/me, and the redirect leg is exercised end to end.
  Knock-on: `a_307_never_lands_on_a_blind_holder` now passes for the
  discriminating reason (the positive control redirects) instead of
  vacuously. And routes.toml oversold one clause — the redirect leg is
  client-facing but the *bytes* leg is node-keyed either way; it says so
  now. Pinned in `a_client_facing_blob_get_redirects_to_a_member_holder`.

The **third blind hunt** (`fed/tests/conn_blind.rs`, the offline/journal
plane: the real `client::conn` core against real in-process chunk doors,
over `conn_driver`'s harness) confirmed eight promises green and caught
four, all in the client core and the socket loop it dials — not in fed
or blob:

- **Online before the doorman answers — RESOLVED.** `session()` reported
  `Status::Online` the instant a token existed, before the whoami probe
  came back — so a garbage, expired, or already-revoked token (the door
  downgrades a bad cookie to `public` rather than refusing the upgrade)
  still opened a websocket and the core called itself online on a dead
  session, instead of offline.md's `Status::SignedOut` ("the journal
  keeps everything and waits for a re-login — never a spinner"). Online
  is now only reported once the probe resolves as somebody, or
  immediately for a session that isn't probing at all. Pinned in
  `a_garbage_token_signs_you_out_and_the_journal_waits`,
  `an_expired_token_is_a_sign_out_not_a_spinner`, and
  `a_revoked_users_dial_is_refused_but_their_words_survive`.
- **A revoked session that keeps writing — RESOLVED.** `handle_socket`
  only re-checked `opts.valid` (the revocation watermark) on the 20 s
  ping tick, never on an incoming message — so an already-connected,
  already-revoked session could keep writing indefinitely between pings.
  The incoming-message arm now runs the same check the ping tick already
  did, closing the socket immediately on the wire's word. Pins promise
  17. Pinned in `a_revoked_user_writes_no_more_even_on_a_live_socket`.
- **A restart that badges nothing — RESOLVED.** `run()` never published
  the journal's pending state at startup while offline, so a restarted
  app with queued notes showed no grey check until a connection existed
  — offline.md promises "pending wears the grey check" unconditionally,
  not "once online." `run()` now publishes pending once at startup,
  before the connect loop, so a disk-held queue badges with no
  connection needed. Pinned in
  `the_queue_survives_a_restart_and_says_so_before_anyone_asks_the_node`.
- **A remint that never drains — RESOLVED.** `remint()` re-queued a
  refused create under a fresh id but never set `draining = true`; if the
  refusal that triggered the remint was the last op in flight, nothing
  re-armed the drain and the reminted note sat queued forever —
  offline.md's "re-minted by the core, conflict-free" isn't conflict-free
  if it never lands. `remint()` now sets the drain flag itself. Pinned in
  `a_taken_id_is_reminted_and_both_notes_survive`.

**A fifth bug, found by accident rather than by a hunter's cell — and the
most serious one yet.** Chasing an intermittent `agent test talebox`
failure that only ever showed up under the full it-suite (never in
isolation) led to `common::utils::wait_terminate()`: an `async fn` that
registers its Unix signal handlers only when first polled, not at the
call site. Both `talebox::serve::run` and `common::node::solo` (and,
unfixed until this pass, `lasna::main`) awaited it only in a final
`select!` that runs *after* every listener has already bound and started
serving — potentially minutes of real boot time later, under load. A
SIGTERM landing in that window hit Rust's default disposition (terminate
immediately) instead of being caught, killing the box with accepted
writes unsaved. This is real and shippable: any supervisor (systemd,
docker, `dev down`) sending SIGTERM early in a slow boot could lose data
in production, not just in a test. Fixed by splitting the function into
`terminate_signal() -> impl Future<Output = ()>` — a plain `fn` that
registers the handlers immediately when called — plus `wait_terminate()`
kept as a thin async wrapper for a caller with no gap to protect. All
three callers now take the future eagerly, before their listener binds,
and await it later. Worth calling out on its own: this is the second time
in the matrix's life that a full-suite-only flake turned out to be a real
concurrency bug (the first was net_testing.md's asymmetric-silence
class) rather than noise — a pattern worth treating as a lead, not a
retry target, whenever a test passes alone and sometimes fails alongside
its siblings.

## Why

The weather work (docs/net_testing.md) proved a pattern twice in one
week: a seam plus paused time turns a bug class from "found by a human in
a multi-minute lane, if ever" into "found by a seeded test in
milliseconds" — the asymmetric-silence starvation and the stranded-op
drain bug both walked that road. The matrix generalizes the pattern: stop
hand-picking scenarios and instead span the *dimensions* the scenarios
live in — topology, membership, weather, drivers, faults — with
invariants checked at quiescence, so the combinations nobody thought to
name get rolled anyway.

Coalescing is the point, but coalescing **cost** would kill it: a single
command that drives real boxes through every combination is the
7-minute-lane-nobody-runs, multiplied. So the matrix is one *entry
point* over three floors, and breadth lives only where a ticket costs
milliseconds.

## The three floors

| floor | what | cost | randomness |
|---|---|---|---|
| **A** | in-process nodes (`fed/tests.rs` harness: `Box_`, `mesh`, `Road`s, weather, connector seams), paused time, invariants at quiescence | ms–s per cell | seeded, printed on failure |
| **B** | named cells against real boxes: rendered nginx, `tcima` per link, real drivers (client_headless, app_headless, dacru) | minutes per cell | **none** — fixed profiles only |
| **C** | floor A cells with random coordinates in bulk (the soak, `#[ignore]`d) | seconds–minutes, by hand | the lottery |

One command owns them (`scripts/test.nu`):

```
test matrix                     # floor A named cells (~11 s)
test matrix --soak 24           # floor C; ~12 s a roll — 200 is a ~40 min sitting
test matrix --seed <n> --soak 8 # replay a losing ticket's neighbourhood
test matrix --cell <name>       # one floor B cell, real boxes — planned
```

The soak prints every roll's coordinates and elapsed seconds before
running it, so a wedge (a silent minute) and the ordinary bill (a ticking
list) are distinguishable while a human watches.

A failing cell prints its full coordinates — topology, weather, ops,
seed — and docs/testing.md's promotion convention applies unchanged:
coordinates become a named test; a named test that stops reproducing
demotes to a fixture.

## The dimensions

| axis | values | machinery |
|---|---|---|
| topology | N boxes; pair, triangle, star, chain; per-box `addrs` or NAT'd | `mesh(seats, epoch)`, `Road` registry connector — built |
| membership | 1 or 2 root-capable boxes; join/leave mid-cell | `Seat.root` — built; join ceremony as an op — planned |
| weather | per link, per direction, `Sky` schedules, seeded | built (instrument 1) |
| drivers | fed ops (seal, sign, pen move); client conn loops (journaled writes, drains); headless client / app shell / dacru mount / uploader / watcher | fed ops built; conn driver built (real core against real chunk doors, `fed/tests/conn_driver.rs`); the rest are floor B |
| faults beyond weather | crash points (seeded SIGKILL mid-write), ENOSPC, clock skew, version skew, real rate limits | all planned; clock skew waits on the `test_clock` seam |
| scale | op counts, dataset counts, watcher counts; `--load` on floor B for by-hand capacity runs | planned |
| invariants | same doc epoch everywhere; per-dataset high-water agreement; journal drains exactly once; no rollback below high-water; pen exclusivity | `converged(nodes, datasets, seed)` — built for the first two; the rest land with their drivers |

## The catalog — floor A

| cell | pins | status |
|---|---|---|
| `fork_two_roots` | equal-epoch divergent docs converge deterministically (lower digest wins); a later single-signed epoch still heals | **built**, resolved above |
| `poison_pill` | non-owner forged head refused by ownership; the ceiling band refused and a wedged high-water self-heals, blast radius held | **built**, resolved above |
| `epoch_chasm` | a 50-epoch gap closes in one fence, no chain replay; late (lower) docs refused | **built** |
| `firehose_logic` | writers at A and C, many datasets, hundreds of seals under storm → exactly the final seq everywhere, middleman included | **built** — the named cell runs 2 datasets × 4 rounds per writer (four datasets all told); `--soak` rolls 2–8 × 5–25 |
| `roaming_journal` | a conn client queues against A, drains against C; op-id idempotence across doors (chunk's per-box `OpRing` — which rides the snapshot a pen-move restore unseals — + the D3 carried-head window over the real fed wire) | **built** — `a_journal_queued_at_one_door_drains_at_its_successor_exactly_once`, plus a driver smoke cell for the first-ever real-client–real-chunk meeting |
| `watcher_lag` | a slow subscriber against a fast writer: `WIRE_QUEUE` lag skips the oldest with a warning, never a disconnect — heads/docs repaired by the next beacon, pings lost finally | **built**, both halves: the transport (peer sessions, matrix.rs) and the client-facing `handle_socket` lag (conn_driver.rs, `a_client_that_lags_the_fanout_loses_pings_but_never_its_socket`) |
| `redrain_past_the_ring` | a write acked but not yet sealed when the phone died goes again on reconnect, after the person's other writes pushed it out of chunk's per-user dedupe ring (`RING_SIZE` = `AWAITING_MAX` = 256; CLIENT-7): it must land nowhere new — no second note, no conflict copy of an edit that already landed | **built**, green both legs (2026-09-07) — `a_create_the_ring_forgot_goes_again_and_makes_no_second_note` (the door says `IdTaken`, and a tail entry is never re-minted); `an_edit_the_ring_forgot_goes_again_and_mints_no_copy` was red — the stale base minted a conflict copy of the edit's own content, a visible double landing inside promise 2's letter and outside its spirit — until chunk's `DB::fast_forward` learned that a stale base carrying the note's current words lands as itself: `Applied` with a fresh `seq`, no history step, nobody notified (`a_stale_base_carrying_the_current_words_is_not_a_conflict`) |
| `staged_reunion` | non-owner staged write while parted + owner edit of the same resource → merge/conflict copy, never silent loss | wants stage + chunk in the harness; walkthrough 3's pending leg |
| `engine_convergence` | one dataset, two in-process boxes: the op-logs union through the four verb messages and both folds agree; a partition with one concurrent edit converges to identical state plus **exactly one conflict copy**, derived from the losing op, in either delivery order; the fold's per-author marks ride a seal and refuse a rewind per author | **built** — cell 6, `a_partitioned_pair_converges_to_identical_state_and_one_conflict_copy`; positives and gaps recorded below |
| `chunk_fold` | two in-process boxes, one chunk dataset: concurrent edits union both ways to identical rows and exactly one conflict copy, its id derived from the losing op; deletes are tombstones; eight seeds of arbitrary interleavings fold to one state | **built** — `matrix::chunk::a_partitioned_pair_converges_to_one_state_and_one_conflict_copy`, plus chunk's `arbitrary_interleavings_fold_to_one_state` property test |
| `auth_roster_fold` | a roster fact minted at one in-process box unions to the other and folds identically; a box-signed session verifies at both and dies with the key's epoch; a revocation at one refuses a token at the other and a replay is a no-op | **built** — `matrix::auth::a_roster_folds_identically_on_both_boxes_and_a_revocation_travels`; the live receiver is the named gap |
| `address_moves` | a box's record seed points at a dead address and its own signed reach card carries the live one; a peer dials seed-then-card and the wire forms while the epoch and the root's signature do not move | **built** — `matrix::discovery::address_moves` |
| `marks_gate_the_trim` | a checkpoint drops each author's facts only down to what every live peer's seal covers: A holds three anna facts + one john, B only anna's first, so anna #1 goes and anna #2/#3 and john's stay; a peer with no believable head withholds all; no peers trims to the checkpoint; and a drop never lowers a mark | **built** — `matrix::marks::marks_gate_the_trim` over two in-process boxes and real `Heads`, with the common unit (`spine::tests::marks_gate_the_trim`) and the floor unit (`pool::tests::the_live_floor_is_the_minimum_every_head_names`) |
| `clock_skew` | a box ±hours; aging and freshness under skew | waits on `test_clock` |

## The catalog — floor B

Fixed profiles, a handful of cells, each chosen because it adds stack
reality floor A rightfully mocks — never breadth.

| cell | pins | expected color on arrival |
|---|---|---|
| `half_open_recovery` | the dialer against `silent` through real `CONNECT_SECS` and back — net_testing's open check, absorbed | green |
| `ping_vs_proxy` | the 20 s ping vs nginx's proxy timeouts under storm latency — an nginx claim, untestable elsewhere | unknown |
| `media_firehose` | scaled-down upload burst (images + video) at A, watcher at C: exactly-once acks, conversion queue drains (`202 + Retry-After` finally automated), seen bytes serve; `--load` scales it by hand | **red** — the cross-node view ping is a named gap (testing.md), and this cell makes it an assertion |
| `rate_limited_drain` | the drain against real `RATE_LIMIT` settings: 429 must pace, not strand and not hot-loop (`Posted::Unreachable`'s reconnect lean is the suspect) | likely red |
| `crash_points` | seeded SIGKILL mid-seal / mid-journal-append / mid-doc-accept, restart, invariants; a client restored from an old journal replays without double-apply | unknown |
| `version_skew` | box N vs N+1 on one wire; an update wave (`Gate::satisfied`) rolling during a silent link | unknown |
| `fuse_driver` | dacru mount as a writer under weather; an editor against a stalled mount | dacru has no harness at all today |
| `full_house` | dozens of sockets on one box; `close_for_users` storm during a pen move | unknown |

Floor B needs: `fed.nu` generalized from fixed north/south/pi to N boxes,
per-link `tcima` shims (the config already takes multiple links), and
driver steps for client_headless / app_headless / dacru.

## Who asserts what

**The blind rule (AGENTS.md) governs authorship here.** New hunt cells
are written by an author holding only the contract — docs, promises.toml,
public signatures, harness helpers — never the implementation; they live
in `fed/tests/blind.rs` (the doc/head/wire plane) and
`blob/tests/blind.rs` (the bytes plane). An author who has read `accept_locked` can only
re-derive `accept_locked`. Sub-agents enforce the fence: a fresh agent
has no memory of the source. Only the fixer reads source, and only once
a cell is red.

docs/testing.md's rule, unchanged: a claim belongs to the cheapest
harness that can make it honestly. The matrix adds no fourth harness — it
is a *coordinate system* over the existing ones. Floor A is the weathered
lib suite grown wider; floor B cells are `test fed`/`test app`-shaped
lanes with names; floor C is the soak. Anything a floor B cell proves
that floor A could have proven gets moved down, the way the lane's log
greps once did.

## Build order

| step | what | status |
|---|---|---|
| 1 | floor A scaffolding (`mesh`, `converged`) + fork / poison / chasm cells | **done** — three findings pinned |
| 2 | design decisions on the findings (owner-vs-signer guard; fork refusal or loud surfacing; a wedge rescue path, if any) — then fixes, red-first against the pinned cells | **done** — all three fixed red-first, cells renamed to the new promises |
| 3 | `firehose_logic`; `test matrix` in nu (floor A names + `--soak`) | **done** |
| 4 | conn driver into floor A: the real `client::conn` core against a real in-process chunk socket, two doors — unlocks `roaming_journal` and `watcher_lag`'s socket half | **done** — and deliberately *not* through `TestConnector` (that seam is unreachable from talebox, and honestly so): the core's default `connect` dials a loopback listener — real upgrade, real brotli, real PASETO cookie |
| 4b | third blind hunt over the conn driver (`fed/tests/conn_blind.rs`): offline.md's journal/drain/revocation promises over the real wire | **done** — 14 cells, 4 confirmed bugs, all fixed red-first; see findings above |
| 5 | floor B: `fed.nu` N-node + per-link weather + drivers; first cells `half_open_recovery`, `ping_vs_proxy`, `media_firehose`, `rate_limited_drain` | the real lane work |
| 6 | `crash_points`, `version_skew`, `fuse_driver`, `full_house`, `staged_reunion`, `clock_skew` | as findings and seams allow |

## Honest limits (named, per house rule)

- **Paused time still leaks wall-clock aging** (`pool::now_secs`,
  `PEER_DOWN_SECS`) — the `clock_skew` cell waits on the `test_clock`
  seam rather than pretending.
- **Load numbers are not a gate.** Floor B's `--load` runs are by-hand;
  capacity claims vary per machine and a flaking gate is an unused gate.
- **The browser/webview is not in the matrix.** Pixels and webview
  realities stay with docs/app_testing.md's lanes 2–3.
- **FUSE and the kernel are floor B only** — a stalled mount cannot be
  mocked honestly in-process.
- **Seeds reproduce with high probability, not certainty** — tokio's
  scheduler; the promotion convention is the mitigation.
- **A seal that rides the wire costs ≈80 ms of real time** on the
  instrument (measured; linear in seal count, indifferent to pacing —
  three storm roads' worth of pushes, verifies and two `write_json`s per
  accept, per holder). Floor A cells are sized to that budget; bulk
  coordinates belong to the soak, not to a named cell.
- **The conn-driver cells run in real time, not paused** — a paused clock
  auto-advances whenever the runtime is idle, which races real TCP
  readiness and fires the client's real-time timeouts spuriously. Loopback
  keeps them cheap anyway (all three cells ≈2 s together).
- **Chunk's `Conf` is process-global**, so in-process doors share one
  sealed-sequence watch and nothing in the driver seals: acks carry no
  `seq` and entries clear at ack. The awaiting-durable tail's crash
  redrain itself runs on floor A since 2026-09-07 (`redrain_past_the_ring`
  makes the tail the way a seq-carrying ack does, `Journal::ack`, then
  pushes it out of chunk's ring by hand); only the seal — the leg that
  clears a tail for real — stays with floor B's `crash_points`. Likewise
  the pocket's
  `union/registers` leg needs the one process-global pool and the plane's
  gossip — two boxes in one process can't both hold them — so the
  client-side carried-head clearing is pinned with fakes in `client` and
  for real on floor B. The D3 window itself does ride the real fed wire
  in `roaming_journal`.

## The anchor blind hunt (2026-08-31)

Three fresh authors, one cell file each, contract-only (anchor.md,
lanli.md, dacru.md, promises.toml, offline.md, talebox_plan.md + the
`node` harness): `anchor_blind_ingest.rs` (17 cells), `_filing.rs`
(17), `_progra.rs` (13). **45 GREEN, 2 RED** — both in the ingest/attic
cells, both confirmed bugs against the seam census, both fixed
red-first:

- **Receipts never converged.** anchor §seam census promises the
  receipt as an immutable blob + a tree entry under
  `hosts/<host>/.receipts/` + a vreji event pointing at it; the receipt
  only ever lived in dacru's local data dir. Fixed: `dacru ingest`
  converges the final receipt (refusals and all) after the send —
  content-keyed blob, upserted entry `hosts/<host>/.receipts/
  <root-key>.txt`, so a re-run with an identical receipt moves nothing;
  kurji's tree door logs `media_ingest_receipt` with the blob hash for
  entries filed under that corner. Best-effort: a failed convergence
  warns and the next run heals it, never a failed ingest.
- **The faithful mirror dropped symlinks.** anchor §spine calls
  `hosts/` "faithful, unjudged", kurji's tree already had
  `EntryKind::Symlink` and the attic UI a renderer for it — but dacru's
  walk sent nothing: name and target lived only in the receipt line.
  Fixed: the link's *name* rides the manifest as a `symlink` entry (no
  blob — its target stays in the receipt, bytes never carried); two
  in-tree tests that had pinned the dropping behavior were flipped to
  the doc's promise.
- **Follow-through:** lanli's sweep now treats exactly
  `hosts/<host>/.receipts/` as machine matter — walked for its hashes
  (so receipt content is never mistaken for an unfiled app upload) but
  kept out of every listing, view and facet. Only that corner: a
  dot-named folder a user ingests on purpose files like anything else
  (first attempt darkened every dot component and the harness's own
  `.tmp` roots went invisible — the scoped rule is the lesson).

Named untestable through the public surface (the authors' honest
list): kill-9 mid-ingest determinism (the white-box `ingest` suite is
the gate; idempotence half covered), the type-level `shared`-on-`kept`
wall (no HTTP path exists — which is the point; its observable shadow
is pinned), boot-speed/no-sweep claims, GC grace (no public GC door),
vreji legs on standalone services, EXIF-beats-name (needs real probe
converters), tier-3 embedding promises (stubable, out of scope this
hunt), "pushes serialize at the owner" (no observable ordering
contract). Two author-side wrong expectations were fixed as author
bugs, never by weakening a doc assertion: proposal rows carry no `b3`
field, and a missing facet key answers honest ENOENT (`Nothing
there.`), identical for keys the asker can't see — the no-side-channel
probe that grew out of it passes.

### The librarian re-hunted (2026-09-05)

The groups design (`docs/lanli.md`, settled 2026-09-05) retired the
tiers, and `anchor_blind_filing.rs`'s 17 cells encoded them — 11 red
on the rename alone. Re-authored blind against the new doc (the tier
cells moved to the promises that replaced them: `JUDGE_BUDGET` per
pass, judgments at `UPSTREAM_URL` only, `judge_group`'s shape, cards
with `kind`, the hand path under `FILE=0`) and grown by six cells for
the doc's new promises: 24 cells, **21 GREEN, 3 RED**. Two things the
author learned the hard way and pinned in the harness rather than the
doc: the librarian probes a box with `GET /v1/models` before every pass
(the doc's patience — not a model call, never counted as one), and the
boot runs two passes (the sweep and the connect-ping), so a budget is
asserted as the per-pass wall the meter reports, not as a wire total.
The reds, each the doc's promise against the door's answer:

- **A `leave` at depth two under `hosts/` unfiles silently.** lanli.md
  §Judgment: "A leave at depth two or less under `hosts/` … renders as a
  yes/no card ('Leave `hosts/laptop/old` alone?') and covers nothing
  until a person says yes." Observed
  (`a_leave_near_a_machines_root_is_a_yes_no_card_that_covers_nothing_until_yes`):
  one judgment, `group: dir hosts/oldbox/disk (4 files, 1 dirs)` →
  `leave`; `GET /proposals` answers `[]`, `GET /left` answers
  `[{what: dir, path: hosts/oldbox/disk, count: 4, …}]` — the machine's
  root folded with its subtree, `misc-a` beneath never judged on its
  own, nobody asked.
- **Stampless drops chain by the phone's rule, not the drop's.**
  lanli.md §Groups: a clock chain is "records that predate the stamp:
  one owner's drops whose `created` sit within `GROUP_GAP_SECS`" — the
  stamped one-file rule (`SINGLE_GAP_SECS`, hours) is the other clause.
  Observed (`a_stampless_drop_a_minute_apart_is_two_groups`): three
  single uploads through the web's `POST /kurji` with no `X-Batch`, the
  third 3.5 s after the second under `GROUP_GAP_SECS=2`, judged as ONE
  pile: `group: one by one around 2026-09-05 08:32 (3 files)` listing
  `pic-a.jpg`, `pic-b.jpg`, `pic-c.jpg`. The "one by one" chain is the
  phone's SINGLE_GAP rule applied to stampless singles; either the doc's
  table is wrong about which clause a stampless single belongs to, or the
  grouping is — the fixer decides, and the 33-file lesson (§what went
  wrong) says a stampless pile a minute apart was the bug being fixed.
- **A dismissal never reaches a prompt; a nudge does not re-judge a
  standing judgment.** lanli.md §Judgment: a standing judgment is
  re-asked when "the group is nudged … a person told or answered
  something about it"; §Memory: "Answers — accept, dismiss, undo, the
  text of every answer — are remembered against group identities and
  read back into the next judgment's prompt." Observed
  (`a_dismissed_card_is_not_re_asked_after_a_re_judgment`): `misc-a`
  judged once (`ask`); after `POST /proposals/dismiss {group}`, two more
  sweeps and a nudge on `hosts/oldbox/disk/misc-a`, the box saw no
  further judgment — "still 1 judgments, none since the no". The card
  itself stays closed (that leg is green), but the model is never told
  the person said no. Contrast the (then-green, since retired with the
  `ask` verdict — `slepau/talebox/tests/it/anchor_blind_filing.rs`)
  `an_answer_with_no_date_closes_a_question`: an answer WITH text did
  re-judge and the prompt carried "random files :/" as told — so it was
  the text-less answers (dismiss, and presumably undo/accept) and the
  nudge-on-judged path that fell through.

Named, not asserted: `by-date/` still falls back to an mtime for a file
with no EXIF and no name date (the `.dat` corpus shows under 2021), while
the doc's refusals say "Only a person's word, EXIF, or a name dates a
thing" — the facet view and the receipt (which does read `taken` alone:
green) disagree about what a date is, and the doc should say which.
`LISTING_CAP` is named by the doc but is not a config knob (the default
of 200 holds). A `JUDGE_BUDGET` of zero still probes `/v1/models` each
pass — not a model call, but a request to the box the household set to
none.

#### The render layer, hunted fresh (2026-09-08)

Phase 7 reshaped the librarian into a placard-writer and stood views up
beside it, so the gate asked for a hunt the reshape had to *earn*:
a fresh agent, `docs/{kurji,lanli,dacru,anchor}.md` + `promises.toml` +
the harness, and an explicit fence around every source file the phase
touched — including this branch's own `git log`, which is the
implementation wearing a different hat.

`anchor_blind_views.rs`, 19 cells: **15 green, 4 red.** All four were
real bugs — none was a wrong expectation, and none needed an assertion
weakened. Fixed red-first the same day.

- **A view with a meaning filter answered nothing at all.** The whole
  point of views — `docs/kurji.md`: membership "in the user's own
  vocabulary" — was dead the moment a librarian was actually reachable:
  connection accepted, zero bytes, forever. `db/views.rs`'s `lanli_ask`
  used a **blocking** `reqwest` client inside an async axum handler,
  underneath a held `db.read()`. In debug that panics (reqwest's wait
  builds and drops a shell runtime; dropping a runtime inside async is
  refused) and the handler's task dies mid-connection. **In release it
  would not panic — it would quietly block a runtime worker with the DB
  lock in hand.** It read green everywhere because no shipped config
  named a lanli, so no test had ever taken the path. Two agents found it
  the same afternoon from opposite ends: this hunt, and the author of
  the seam's own join cell. Fixed by asking each distinct meaning filter
  over an async client *before any lock is taken*, and splitting the
  fence into plan → ask → commit so a told is never a network hop under
  `db.write()`. The dev lane now names a lanli, so the path is exercised.
- **Nothing in the system ever wrote a `label` told.** `POST /correct`
  accepted a `label` and silently discarded it, so `POST /resolve
  {label}` answered nothing and the write-semantics table's "label —
  always invertible" was false. Worst on a box with **no model**: the
  `/when` reader was the only thing that ever set a label, so a drop-in
  wrote a sentence nothing could look up again. `person` and `event`
  stay honestly empty — those absences are named in `docs/lanli.md`.
- **The attic's refusal was a 500 with an empty body.** The wall itself
  held (its own cell is green), but the household got a server fault
  instead of the sentence telling them what to do. `DbError::Custom` is
  the one variant mapped to 500; a refusal is not a crash, so
  `DbError::Refused` now exists — a 403 whose whole body is the
  sentence. One instrument in the cell moved with it (the body is bare
  text, not JSON, matching every other refusal door); the promise it
  asserts did not.
- **`GET /told` never answered an author their own words.** It answered
  `[]` without a `?b3=`, so nothing could show a person what they had
  said, and nothing could discover the id `DELETE /told/{id}` wants.
  `docs/lanli.md` §Memory calls told a table; it is one now.

Four things the hunt could not write a cell for, reported as findings
because an ambiguity in a settled doc is its own bug: the starter set's
middle member was named "people" in `docs/kurji.md` and "added by hand"
everywhere else (the doc was wrong, and it minted nothing); starters
minted only on `GET /views`, so a person whose first act was creating a
view never met them; `GET /kurji/timeline` is counter-only while the doc
called `by-date` "just a view over everything" (two surfaces, both
right, the doc conflated them); and every dacru-ingested record carries
`name: ""`, because `client::batch::multipart` frames its parts without
a `filename=` — located, out of the wave's scope, left named.

Still untestable through the public surface, and said so rather than
faked: the mount half of seam 4 (four doors, the collapse, a view dir
that never moves a file) needs a real FUSE mount, and `fs.rs`'s syscall
dispatch has no test at that layer.

#### Reconciled against the shelves design (2026-09-06)

The three reds were fixed red-first the same morning against the groups
doc (ba2a964d: the guard's depth, the gaps as knobs, answer marks + the
nudge step-around) — and that evening 075f577e rewrote `docs/lanli.md`
into the shelves design, so the cells were re-read against the new
contract:

- **Root-leave guard: cell retired.** The shelves doc retires the
  promise itself (§Judgment: "The root-leave guard is retired … nothing
  files now, so nothing can unfile"). The safeguard's replacement is
  annotation-over-placement plus visibility — the `system` shelf stays
  in search and the mount, explains itself, children still get looks at
  low priority, `worth_a_look` outranks the cover, one correction
  reverses it — all seam 1–2 gates, not this suite's. The guard code
  stands until seam 2 pays it down, gated in-crate (pass.rs,
  proposals.rs); a note marks where the cell sat.
- **Stampless chains: promise stands, cell stands.** §Groups keeps both
  chain clauses word for word (stampless within `GROUP_GAP_SECS`,
  stamped one-file drops within `SINGLE_GAP_SECS`); the 09-05 fix
  carries over. Green as written.
- **Dismissal memory: half retired, half re-authored.** The answers
  state machine dies with the card economy (§Memory: "a dismissal loses
  its object when nothing is proposed"; `/proposals*` retires at seam
  4) — the dismissal legs go with it, and answer *texts* folding into
  told was pinned green by `an_answer_with_no_date_closes_a_question`,
  since retired with the `ask` verdict (`slepau/talebox/tests/it/
  anchor_blind_filing.rs`) — no live cell pins that leg now. The nudge promise survives verbatim (§Judgment: "A nudge
  steps around the rule and re-reads the group as it stands; … an
  unchanged group answers free"), so the cell is re-authored as
  `a_nudge_re_reads_the_group_as_it_stands_and_the_cache_prices_it`:
  one new file under the growth rule spends nothing; the nudge re-reads
  it (one call, the newcomer in the listing); a second nudge with
  nothing changed spends nothing. Green.

The named-not-asserted trio, each asserted or made true:

- **by-date's mtime fallback: the doc decided, the code lied, fixed.**
  The shelves doc is unambiguous twice over (§Shelves: by-date is fed
  by "EXIF, names, told"; refusals: "Only a person's word, EXIF, or a
  name dates a thing") — an undated content now earns no `date/` key,
  sits in no by-date at all, and stays findable by kind and search
  (lanli `db::keys_of`/`facets`). `a_name_date_beats_mtime_in_by_date`
  grew the undated corpus file and asserts the absence; the in-tree leg
  that had pinned the fallback ("mtime files it") was flipped to the
  doc's promise — the 08-31 symlink precedent.
- **`LISTING_CAP` is a knob now** (`judge::listing_cap`, named by the
  doc's config paragraph and config/lanli); the listings cell sets 150
  over a 210-file dir and the prompt cuts at exactly 150.
- **A budget of zero touches nothing.** `pass_once` skips the awake
  probe when the budget is zero — the doc now says it ("the household's
  word whole … no judgment, and no asking whether it's awake"); what
  the cache holds still applies free and labels still render.
  `a_budget_of_zero_means_zero_calls` asserts the wire saw ZERO
  requests, probes included.

One flake stabilized in the re-run, reported not hidden:
`a_nudged_group_is_judged_first` pinned "judged next" as the very next
chat, but a pass already in flight when the nudge lands has taken the
nudge queue as it started — its one budgeted judgment can slip in
ahead. The cell now allows exactly that one in-flight judgment of
slack — same class as the boot's two passes the 09-05 author pinned in
the harness, and the front-of-queue promise still asserted. The suite
stands at 22 cells (one retired, one re-authored), all green; lanli's
85 in-crate tests and the `lanli`/`mount_facets` it-suites green with
the flipped leg.

## The first real watch (2026-09-09)

Not a hunt: field notes. The first real end-to-end rehearsal of the
dacru → kurji ingest pipeline — `dacru watch` on a home directory —
surfaced a family of large-file/streaming gaps, filed here the day
they were found (source: the first real watch/rehearse run). Fixes are
underway as a four-commit plan: entries marked **fix in flight** ride
its first two (commit 1: honest failure semantics; commit 2: sliced
blob door); commit 3 (streaming everywhere else — the client's
whole-file RAM copies, nginx's request spool) and the two relatives
that landed with its fourth (the bundle door, the media cap) are
marked **fixed**; the rest are **open**. Line numbers are from the
tree at finding time — grep the quoted code, not the number.

- **An oversized blob rides alone into a wall it can never pass —
  **fixed**.** `client/src/batch.rs::split` (L124-141) gave a blob
  past `MAX_BYTES` (128 MiB) a request of its own; nginx caps the
  kurji plane at 200M (`config/routes.toml:56` → the rendered
  `media.part`) and axum at 200 MiB (`slepau/kurji/src/serve.rs:341`),
  so the request 413s on every attempt. Worse, the ordering: once the
  first pass lands the small-file prefix, the missing set *began*
  with the oversized blob — from pass 2 onward zero bytes crossed for
  that folder. `client::batch::plan` partitions anything past one
  request's worth onto the sliced door now, and
  `the_plan_sends_the_big_ones_to_the_sliced_door`
  (`client/src/batch.rs`) pins it: nothing rides alone into a wall.
- **A mid-send 4xx aborts before the tree files — content lands
  nameless, the folder invisible — fix in flight.**
  `dacru/src/send.rs:182`'s `?` returns before `batch::tree`
  (send.rs:217): blobs from earlier batches get kept records with no
  filename and no `hosts/<host>/…` entries. Nothing appears in the
  mount; nothing records why.
- **The watch loop retries a hopeless request identically every 60 s,
  expensively, and status lies — fix in flight.** No backoff, no latch
  (`dacru/src/watch.rs:285-353`); each pass re-read the whole
  oversized file (~1.8 GB) into RAM twice (`client/src/batch.rs:313-321`,
  `155-175` — a ~3.6 GB RSS spike per minute) until commit 2's slicing
  bounded it, and commit 3 streams the batch lane off disk outright —
  a send now holds one 256 KiB buffer, never a blob. `bump_status`
  (watch.rs:348) stamps `last_sync` even when a folder failed, so
  `dacru status` reports a healthy watch; `watch --once` exits 0 on
  failure (watch.rs:350-352); the 413 lands nowhere durable (the
  receipt is written only on the Ok path, watch.rs:195); and `sent=`
  in receipts counts planned, not crossed (send.rs:155-157).
- **`receipt.txt` refusal lines are wiped by the next pass — fix in
  flight.** `ingest::write_receipt` truncates via `fs::File::create`
  (`dacru/src/ingest.rs:709`) while `send::receipt_refusals` appends
  (send.rs:282) — a refusal recorded after the walk is erased 60 s
  later.
- **The progra bundle door is dead through nginx and buffers bundles
  in RAM ×3 — fixed.** progra had no `max_body` in `config/routes.toml`
  (L118-122), so nginx's default 1 MiB `client_max_body_size` applied
  to `POST /progra/repos/bundle`; the handler takes `Bytes` whole
  (`slepau/progra/src/ends.rs:201`), `anchor::keep` built a full
  multipart copy (`slepau/progra/src/anchor.rs:86,182-198`), and hop 3
  (anchor.rs:112-118, `bytes.to_vec()`) POSTs to kurji's media door,
  whose own handler cap was 100 MiB — so even with nginx widened, a big
  repo bundle couldn't land. Fixed: `max_body = "200M"` opens the door
  on every flavor, and `anchor::keep` rides one refcounted buffer — the
  multipart frame streams around the `Bytes`, the echo moves them
  (×3 → ×1). >200M bundles (and the frame's ~300 B under the cap)
  still fall back to the old rungs, receipted — no sliced lane for
  bundles, deliberately. dacru's `RepoShelf` used to read the whole
  bundle into RAM to post it (`dacru/src/send.rs:389-416`,
  `client/src/conn.rs:2449`) — commit 3 streams it off disk
  (`conn::NodeUploader` posts through the body seam, 256 KiB at a
  time), so a 150 MB bundle no longer sits whole in dacru.
- **`media_post`'s handler cap (100 MiB) contradicts the plane's
  200M — fixed.** `MAX_ALLOWED_MEDIA_SIZE = 100 * 1024 * 1024`
  (`slepau/kurji/src/ends.rs:1000`, checked mid-stream at 1049-1054)
  vs `max_body = "200M"` — the web/app drop refused what nginx admits.
  And `POST /kurji/kurji` carries no axum `DefaultBodyLimit` (the raw
  `Body` extractor bypasses it): the handler check is the only ceiling
  on a no-nginx door (app `--bundled`, a family box). Fixed: one
  number — `200 * MB`, its comment naming `config/routes.toml`'s
  `max_body` as what it must match; the mid-stream check stays the
  no-nginx ceiling, now the plane's, and the refusal boundary rises
  with it (so progra's echo fits everything its own door admits).
- **nginx spools every upload to disk before kurji sees a byte —
  fixed.** `proxy_request_buffering` was unset (default on) across all
  flavors: every ingested byte was written to nginx's
  `client_body_temp_path` (`logs/body`), read back and forwarded —
  double disk I/O on the same disk the pool lives on. kurji's
  receiving side streams properly (`field.chunk()` loop → temp →
  verified land, `slepau/kurji/src/ingest.rs:171-193`), so the spool
  bought nothing. Fixed: `proxy_request_buffering off` rides the
  rendered `sites/media.part` (`scripts/nginx.nu`), so it covers the
  media plane on every flavor — the blob plane already streamed
  (`config/nginx/parts/blob.part`). A chunked body (none of ours —
  every client announces a content-length) falls back to the spool,
  which is nginx being careful, not a regression.
- **Live application databases ride the ingest and will churn the
  pool — open.** e.g. `.local/share/opencode/opencode.db` — 4.7 GB,
  rewritten by its app: `docs/dacru.md`'s whole-home-adoption decline
  cites live DBs, but `watch` will carry and re-carry them on every
  change. Candidate: a `named-app-state` rules rung (receipted like
  caches) or a per-watch exclude.
- **`rehearse` should warn when "would save" exceeds the node's free
  space — open.** A first-time user pointed at a 137.6 GB save with
  94 GB free on the node's disk gets no warning; ingest is a copy, not
  a move, plus thumbnail costs on the node.

## The engine spike (2026-09-11)

Wave 2 of `docs/family_implementation.md` — one agent, one write set, the
fold's purity put to the question the whole replication design rests on
(`docs/replication.md`, "The fold must be a pure function"). The wave's own
stop condition was available: if the fold could not be made a pure function
— no wall clock, no arrival order, no local history — report it and let
`write` stay one box everywhere.

**Verdict: YES — the fold is a pure function of the fact set.** The cell
`fed::tests::matrix::a_partitioned_pair_converges_to_identical_state_and_one_conflict_copy`
runs two in-process boxes on one dataset, paused time, no socket. The
common base unions first; then a partition with one concurrent edit on each
side; then the pair exchanges in one delivery order, and the entire cell
runs again with the order swapped. It asserts, and passed on the first
green run:

- both op-logs hold the same facts after union, as sets, in both runs;
- both folds return identical state, in both runs, and the two runs' state
  is identical to each other — delivery order is not part of the answer;
- the concurrent edit lands as **exactly one conflict copy**, under an id
  derived from the losing op (`n~lusab_babad`), the same copy computed on
  both boxes and in both orders.

The mechanism behind it: `common::spine`'s `Fact`/`Fold` (facts are
`(author, op)` with seq and wall time left to the local log; the spine
hands the fold facts sorted by `(author, op id)`, and a fold may re-sort
but may not read a clock or the rows); `client::union`'s `Carried`/`Cargo`
are generic over their payload now, so a spine's `Cargo<Op>` rides the very
verb the client's `Cargo<Entry>` does, unchanged on the wire; and the pool's
seal carries the fold's per-author marks. Evidence: the cell, plus
`spine::facts`/`spine::notes` units in `common` and the mark units in
`pool` (144 pool tests, 291 common tests, `test matrix` green at ~13 s).

What the spike **did not** settle, filed as contract gaps rather than
fixed around:

- **Marks as counts, and the ack sentence that counts can't carry.**
  `docs/replication.md` says of per-author marks: "Acks reach carriers
  without the author's socket, exactly as D3's applied-set already does —
  the seal is the ack." A mark has to be comparable ("a replica refuses a
  mark lower than one it has already seen"), and op ids are random
  proquints with no order, so this build's mark is a **count** — how many
  of that author's facts the fold includes. A count can refuse a rewind
  and can feed GC, but it cannot clear a specific entry off a carrier's
  queue: the carrier holds a run, not the author's first N, and nothing in
  the fact (`client::journal::Entry`: `op`, `resource`, `value`, `base`)
  carries an author-local counter that would place the run. So D3's
  `Applied` window remains the only by-name ack, and it still rides every
  marks-bearing head (a phone on last month's build reads the ops
  unchanged — pinned in
  `client/src/pocket.rs:the_applied_set_reads_back_off_a_carried_head`).
  Either the docs should stop promising ack-by-mark, or facts should grow
  an author-local counter and the mark should name a position. Named here,
  deliberately not decided in a spike.
- **Marks are `~marks` inside the applied map, not a `Head` field.** The
  head's JSON is read by `client::pocket::head_applied` as a plain
  `BTreeMap<String, Vec<String>>`, and a sibling Rust field on `Head`
  would break seven `Head { .. }` literals in crates outside the wave's
  write set (a `Head` cannot default a field). So the ops window stays
  byte-for-byte where it was, and the marks ride one reserved key whose
  value an older reader parses and ignores. `HEAD_FORMAT_MARKS = 3` makes
  the new heads refuse by version to old builds; `HighWater.marks` is a
  real field in `high.json` (old files read as no marks). If a future wave
  wants marks first-class, the seven literals are the bill.
- **The log is the truth, but the front is still trimmed.** `Spine`'s
  `oplog_trim`/`checkpoint_at` still drop the oldest entries, and a legacy
  savefile import writes rows with **no facts** — the fold cannot
  reproduce pre-log state. Under replication both are GC/migration
  questions that only the union of live marks may authorize. The spine's
  new fact API works on the log's current contents; a box that trims in
  front of a live mark is data loss the marks exist to prevent. Wave 3's
  per-service folds and the deletion wave own this; it is a gap, not a
  bug in the spike. **Amended 2026-09-11 (C3):** the marks half is built —
  `checkpoint_at` records a base and trims nothing, `Spine::oplog_trim_marks`
  is the one gate (drops below the checkpoint *and* below the live floor,
  withholds every author it cannot prove), dropped counts ride
  `oplog_marks_dropped` so `Spine::marks` never falls across a trim, and the
  seal lane reads its floor off the peers' real heads. Restore from a pool
  head seeds the head's marks now (every spine service: chunk, auth, kurji,
  progra, zarci), so a restored box's next seal is not refused as its own
  rewind; a legacy savefile's pre-log rows remain the named gap.
- **W6's live leg — FIXED 2026-09-11 (the floor's silence rule).** The
  first C3 spelling read "no wire, no peers" as *no proof needed*, so a
  member box's first seal dropped its whole log — the founder's imported
  roster included. Its own union receiver then rebuilt a blank founder
  (403 on the admin cookie) and a joiner had nothing to fold. The floor
  now follows `docs/replication.md`'s own GC sentence: `None` only with **no
  record in force**; a member box with nothing live gets an empty floor and
  the trim withholds every author. The lane cell
  `tests/it/join_ceremony.rs::a_join_posted_at_south_is_approved_at_north`
  is un-ignored and green (passed 2026-09-11, 26.8 s). **The snapshot road
  landed the same day:** the checkpoint's `Data` is the fold's base
  (`Spine::BASE`, installed before the trim), `Fold::fold_over` folds a
  surviving tail onto it, a schema without one is never trimmed, auth's
  seeded fold carries its ordering witness, and a restored spine seeds its
  marks from the head (all five spine services wired). Cells: `trim_keeps_the_fold` (matrix),
  `a_trimmed_spine_still_folds_the_roster`,
  `the_fold_after_a_trim_is_the_fold_of_the_whole`,
  `a_restored_spine_reports_the_heads_marks`, `a_base_caps_the_trim`,
  `a_trim_without_a_base_drops_nothing`. **Residual, closed 2026-09-22:**
  kurji's schema grew `fold_over` (its ordering witness in
  `slepau/kurji/src/db/fold.rs`), so its media-history trim now drops
  behind a base and the records fold back whole — the cell is
  `the_trim_drops_the_folded_prefix_once_a_base_covers_it` in
  `slepau/kurji/src/db/spine.rs`; a disk-pressure trim is what remains
  owed to the bytes wave.
- **A restored box sealed below its own head — FIXED 2026-09-11 (the
  review's Q2).** Only auth seeded `Spine::seed_marks` from a restored
  head's marks; chunk, kurji, progra and zarci dropped them, so their first
  new fact made the box's own seal refuse as a rewind (`Head for '…' marks
  anna at 1, below the 2 this box has already seen`). Every spine service
  now takes its head's marks through `ladder_with_marks` and seeds them;
  red-first cells (`a_restored_box_seals_over_the_head_it_came_from`) pin
  it per service, auth the green control, and common pins the ladder half.
- **A restricted reserved key.** Marks ride under `~marks`; author names
  are `[a-z0-9_]` (or empty) everywhere one is minted, so no real author
  collides. A service that hand-rolls an `Intake::applied()` with an actor
  named `~marks` would corrupt its own head's window — the invariant is
  named in `pool::head` (this is the same class as `Applied::size`'s
  documented over-count assumption).

## The tavla blind hunt (2026-09-16)

Phase P2 of `docs/tavla.md` §9, under AGENTS.md's blind rule: a fresh author,
the contract only — `docs/tavla_sync.md`, the tavla section of
`docs/family_services.md`, `docs/tavla.md` §0/§7/§12 (§2/§3/§9 for the shape
of what is built), the fixed door promises in `docs/robustness_2026-09-06.md`,
and the `node` harness. No line of `slepau/tavla/src` — body, field or test —
and no existing cell body was read while writing it. The suite is
`slepau/talebox/tests/it/tavla_blind.rs`: 21 cells, run with
`agent test talebox tavla_blind::` — **20 green, 1 red.** Where a turn was
needed the suite starts its own minimal OpenAI-shaped upstream (an accepted
socket that answers SSE frames, a whole body, or nothing at all) and points
both of tavla's model URLs at it; the harness deliberately sets neither.
Two spellings the docs leave unnamed — the POST's `conversation` field and
the sidebar row's `id` — are the web app's, not the service's.

**Green (20).** Views and send:
`a_well_formed_id_the_box_does_not_know_answers_the_empty_transcript`
(`{seq: 0, messages: [], pending: null}`, no sidebar row);
`a_retried_post_cannot_make_two_conversations` (one row, one `.md`, under a
device-minted id); `the_box_saves_the_user_message_before_it_replies` (202
`{conversation, seq}` while the upstream never answers, the view at that seq
holding the message, no `node`/`forked` receipt);
`a_second_send_while_a_turn_runs_is_409_and_saves_nothing` (409, seq
unmoved, the refused text nowhere);
`the_transcript_view_is_seq_messages_pending_and_pending_is_message_shaped`
(the three fields, `pending` an object with its own `node`, `seq` equal
mid-turn — pending grows without a save — and the settled assistant
message's key set equal to `pending`'s, `parts` included);
`the_finishing_save_leaves_pending_null_and_no_node_twice`;
`thinking_rides_pending_and_lands_in_the_saved_message_and_the_file`
(`reasoning_content` deltas show in `pending`, land in the tree, and the
`.md` keeps `[Thinking: …]`); `a_plain_client_still_gets_sse_on_the_post_itself`
(no `detach` → 200 `text/event-stream`, frames, `[DONE]`);
`stop_saves_the_partial_bumps_seq_and_leaves_the_conversation_free` (the
partial saved, seq bumped, a send right after is 202 — the 5 s grace is the
leash); `a_reconnects_first_refetch_is_the_whole_truth` (a watching socket
dies mid-turn; one fresh socket's first read has the ask and the
pending-so-far); `an_upstream_that_never_streams_still_delivers_the_whole_answer`
(pending stays thin, the turn-end save delivers it whole).

Pings and the fold: `a_durable_change_bumps_seq_and_pings_both_resources_with_no_value`
and `renaming_a_chat_bumps_seq_and_pings_the_same_two_resources` (a message
save, the turn's end and a title all ping `conversations` and
`conversations/<id>`, valueless, and bump `seq`);
`a_deleted_conversation_disappears_from_the_sidebar_and_the_file`;
`the_fold_is_the_truth_and_the_file_is_its_view` (delete the `.md`, reboot,
the transcript is whole and `materialize_all` puts the file back);
`a_pre_family_json_conversation_is_not_read` (the clean-install rule: a
planted legacy `.json` is not read, its id answers the empty transcript).

Tavla's version of the house lines: `a_stranger_is_refused_403_at_every_member_door`
(403 at all eight doors probed — `/v1/completions`, `/v1/chat/completions`,
`/v1/models`, `/charts/…`, PATCH and DELETE `/conversations/{id}`, DELETE
`/conversations/{id}/turn`, PATCH `/user`);
`the_body_cap_holds_over_the_v1_door` (BODY_MAX+1 → 413);
`one_address_cannot_flood_the_door` (with `RATE_LIMIT_FACTOR=1`, the sixth
request from one address → 429); and
`a_plain_client_hanging_up_mid_answer_leaves_the_next_send_free` (the loop
frees the conversation and the answer still lands after the client's socket
dies mid-answer — TAVLA-2's fix, re-won blind).

**Red (1) — `dropping_a_message_takes_it_out_of_the_transcript`: a drop the
box records but does not make.** The promise, `docs/tavla.md` §2's doors:
*"`PATCH /tavla/conversations/{id}` — `title`, `effort`, `drop`, as today …
`drop` stays (a person may take their own message out)"*, and
`docs/tavla_sync.md`'s ping row lists `drop` among the durable changes that
save and bump `seq`. The cell settles a 1:1 (an ask, the box's answer) and
sends exactly what `web/apps/tavla/store.js`'s `delete_message` sends:
`PATCH /conversations/{id}` `{"drop": "<the person's own message node>"}`.
The door answered **200** with a transcript view and `seq` bumped; twenty
seconds of polling later the transcript still shows the ask — same node,
same `head`, the answer still under it. The mutation is recorded and
reported, the row the person asked to remove is still there, and the web UI
(`patch_conversation` → `on_view`) replaces its held view with exactly that
returned view, so the delete is visibly a no-op.

Diagnosed rather than guessed: a scratch probe (run, read, removed — not a
cell) dropped the **leaf**, the assistant's last message, through the same
PATCH, and it worked (200, the message out, `head` moved back onto the ask,
`seq` bumped). So the field name and the call shape are right and `drop` is
not wholesale broken: it is the **non-leaf** case — the person's own message
with the answer hanging off it — that is accepted, recorded, and silently
not applied. Whether the intended semantics is "drop the branch below it"
or "re-root the answer" is a design question for the fixer to settle with
the user; either way the door's 200 plus bumped `seq` plus returned view
claim a change that did not happen, and §2's sentence promises one.
Judgement: **the code looks wrong** (the promise is ratified; the door's
answer is the lie, and the doc owes the child case a sentence once the
semantics is settled). Not fixed here — a red cell is the deliverable.

> **The fixer's pass (orchestrator, 2026-09-16): confirmed, and carried
> ignored while the semantics waits on the user.** Read against
> `ConversationTree::head_idx`: a drop whose span covers the whole visible
> path sets the head to `None`, and the op itself calls that "what dropping
> the last message looks like" — so the *intent* to empty the view is in the
> code's own words. What defeats it is the view's fallback: `head_idx`
> answers the newest leaf for a head that names no node, and an explicitly
> cleared head is spelled the same way as an absent one (`metrics.head:
> Option<String>`, and the file's `head:` line is simply not written). So the
> mutation is recorded, saved and pinged, and the transcript shows the
> dropped turn again — a 200 that changed nothing, whichever way the product
> call goes. The call — should ✕ on the only question empty the chat, delete
> the chat, or refuse with a sentence? — is the user's, so the cell is in the
> tree with `#[ignore]` naming this entry rather than weakened or deleted.
> `docs/tavla.md` §2 gets its sentence when the call is made.

**Observations, ambiguities, gaps (no cell).**

- **The transcript view's fields.** `docs/tavla_sync.md`'s block shows
  `{seq, messages, pending}`; the box also carries `id`, `title`, `effort`,
  `effort_used` and `head`. `docs/tavla.md` §3 calls the view "unchanged
  except that each message carries `author`/`name`", so the block was read
  as the load-bearing three rather than an exhaustive list and the cell
  asserts presence, not exclusivity — the doc's block reads as exhaustive
  today and could say "at least".
- **`pending`'s node is a placeholder.** A mid-turn fetch showed
  `pending.node` as a bare 5-letter proquint while the saved node is a
  derived four-part key — exactly the drift `docs/tavla.md` §9 P1 names
  ("the key is a placeholder, not a promise — the save rekeys"). Not a bug;
  recorded because a blind cell comparing nodes rather than key sets would
  red on it.
- **A malformed body reaches the deserializer before the refusal.** A
  logged-out `POST /v1/chat/completions` with `{}` answers **422** ("missing
  field `messages`"), not 403; with a member-shaped body it is 403. The
  promised sentence is about a stranger's request and a well-formed one is
  refused, so the cells send well-formed bodies. The shape leak (a stranger
  can tell the extractor exists) is noted, not judged a broken promise.
- **The retry cell promises one conversation, not one message.** A second
  POST under the same id after the first turn ends appends the message
  again; the green covers the row and the file, not dedupe. Client-minted
  message ids are P8's, deferred by name, so no cell asserts the send's
  dedupe — worth a sentence where P8 is specified, not a bug today.
- **Not reachable from this harness, named:** the **four device rules**
  ("there is no rule five") are the web store's — `web/apps/tavla/sync.test.js`
  covers them and no Rust cell can run `sync.js`, so the ghost's death by
  `seq`, the stale drop and the reconnect refetch's *client* half are
  unasserted here (the box's half of rule 2 — equal `seq`, growing
  `pending` — is pinned); **two-box cells** — the fold's convergence words
  ("a person's message is authored by the person, the answer by the box",
  facts converge on two boxes, a deleted conversation's tombstone
  replicates, the file and the fact agree) need a joined pair and a way to
  read facts, and the built API exposes neither `author` nor facts until
  rooms land — skipped per the brief, and the file/fold half that *is*
  reachable is green; **timeouts** — the idle deadline (5 min of silence)
  and the reaper (15 min) are not waitable in a cell, so the hang rows are
  covered in what they promise about the pen (Stop, a client hanging up)
  rather than by waiting them out; **a dropped ping** has no seam.

## The cold grid's held connections (2026-09-21)

**Asked.** A dense grid in kurji's web app asks one
`GET /kurji/blob/{blake3}/thumb?max=125` per cell (`web/apps/kurji/attic.js`,
`THUMB_SMALL`), the browser gives six connections per origin, and
`attic::thumb` (`slepau/kurji/src/attic.rs`) awaits the whole derive on a
`VersionPath::Queue` — no escape for a deep queue and no stand-in, unlike
`media_get`'s versioned path (`slepau/kurji/src/ends.rs`), which answers
`202 + Retry-After` when `db.build_eta(...) > plan::LONG_BUILD_SECS`. On the
dev box: 605 `max=125_2&type=image/webp` builds in ~3 min, median 1.0 s each
(p90 2.0 s, max 41 s), ~3.1/s — a 100–200-cell window is 30–60 s of blank
cells, and a cell the user has already scrolled away from still holds its
connection (the server finishes abandoned builds on purpose). The client
half: an `<img>` that gets any non-200 bakes itself into the page session's
`no_thumb` set (`Room.svelte`, `Field.svelte`, `Attic.svelte`,
`TreeBox.svelte`), so a bare `202` would have been a regression.

**Found (two things the shape of the ask would have missed).**

1. **The planner's predictor can never fire for a rung of this door.**
   `plan::build_eta` answers `STILL_SECS` (2 s) for every raster, every
   page, every video still — every key `thumb_version` can mint — so
   `build_eta > LONG_BUILD_SECS` is the empty set here whatever the queue
   does. The 30 s constant guards against minutes-long transcodes; the
   measured max 41 s is *queue wait*, which `build_eta` does not see. The
   escape therefore had to be a policy per ask, not the planner's number.
2. **Two spellings of the wait already existed.** `media_get` queued its
   task with the caller's oneshot directly (`db.wlock().queue(task)`) and
   mapped the answer inline; `attic::thumb` sent it over the conversion
   service's mpsc and mapped every failure to `204`. Same queue, same
   merge semantics, two places to keep honest — the "one spelling" the
   fix owed.

**Measured.** New harness `attic::tests::the_cold_grid_asks_six_ways`
(`#[ignore]`d, ~100 s a run; the exact command is in its own doc
comment): 300 real 1600×1200 PNGs (ffmpeg `gradients`, distinct per file)
landed as `kept` records through `ingested`, none of them derived — asserted
`VersionPath::Queue` per record before the first ask — then asked six ways
at once (the browser's own concurrency), every `202` re-asked on the door's
`Retry-After`. Same box, same fixture, same driver; the before rows are the
tree at `bd271ec0` (unpatched) and a same-hour control with the fix's grid
patience temporarily widened back to `LONG_BUILD_SECS`, so the old wait
returned without reverting the commit:

| run | first asks answered now | held | first-ask p50 / p95 / max | all 300 with bytes | spawns/s |
|---|---|---|---|---|---|
| before #1 (`bd271ec0`) | 0 / 300 | 300 | 1929 / 2483 / 2720 ms | 98.5 s | 3.0 |
| before #2 (control) | 0 / 300 | 300 | 2055 / 2345 / 2482 ms | 100.9 s | 3.0 |
| after #1 | 300 / 300 | 0 | 1 / 1 / 3 ms | 83.0 s | 3.7 |
| after #2 | 300 / 300 | 0 | 1 / 1 / 3 ms | 53.8 s | 5.8 |
| after #3 | 300 / 300 | 0 | 1 / 1 / 1 ms | 80.4 s | 3.8 |

Two columns are structural and did not move a hair between runs: every first
ask is answered on the spot under the fix (0 of 300 held, against 300 of 300
before), and a first ask costs ~1 ms instead of ~2 s. The last two columns
are the box's: this is a shared machine, and the conversion queue's own rate
moved 3.0 → 5.8 spawns/s on the *same* fixture — the box was between 1.5×
and 2× slower in some runs. All three after runs came in under both before
runs (80.4 / 83.0 / 53.8 s against 98.5 / 100.9 s), which is the direction
"the whole window queues at once instead of six at a time" predicts, but
two samples on the before side and three on the after cannot separate that
from the box's own load. The numbers to trust are the ask and the connection;
the clock is build-bound either way.

The driver's re-ask round is the door's own `Retry-After` (2 s): a before run
settles in one round (300 held asks), an after run in 27–41 rounds,
4,230–8,044 asks of which 300 were the firsts — probes are cheap enough that
thousands of them cost less than the 300 held connections did. The
conversion service's three own lines, captured by the harness's logger:
every run counted `300 of 300 spawned, 300 succeeded`, and the last run's
fuller line reads `300 scheduled · 7,444 merged · 300 spawned · 300
succeeded` — one call's one build, and the merges are re-asks folding into a
build already queued rather than duplicating it.

**What improved, plainly.** Per-ask latency: a cell's first ask is answered
in ~1 ms instead of holding for ~2 s (the dev box's own measurement was a
1.0 s median, 2.0 s p90 and a 41 s tail — all of it held connections). Held
connections: 0 of 300 first asks in every after run, where every ask used to
hold for its whole derive; a request for a cell the user has scrolled away
from now costs the connection nothing. That is the felt defect: a window can
ask all its cells, and the browser's six slots are not spent on builds nobody
is looking at.

**What did not.** Build throughput and the total time to warm a cold corpus:
both are the conversion queue's clock, and the fix adds no CPU. Cells still
fill at the queue's rate. Any claim beyond the ask — "the grid loads faster"
— the numbers do not support; what the fix changes is who waits, and on what.

**Fix decision.**

- **One helper, both doors**: `slepau/kurji/src/db/wait.rs`'s
  `build_or_come_back(db, task_tx, _ref, wait)` owns the eta, the
  `build_eta > patience` decision, the queueing (the "come back" path
  queues at the same viewer priority `10`), the caller's oneshot and the
  error mapping (`Unbuilt::{NoService, Deleted, Failed}` — each door
  renders them its own way, so `media_get` keeps its 503/410/sentence
  and the thumb door's "couldn't and won't both mean the glyph" holds).
  `media_get` reaches it with `Wait::Viewer` and its behaviour is
  unchanged; `attic::thumb` gained it.
- **The thumb door's policy is per ask, not per door**: an ask whose
  snapped rung is *below* the door's default (`max` < `THUMB_MAX` — the
  grids' `THUMB_SMALL`, a mini) gets `Wait::Cell`, which never holds; the
  browse flow's default look stays `Wait::Viewer` and waits like one
  picture should. This is the brief's "a cold 125 rung" read literally,
  and it leaves the 170–270 px rows' first paint untouched.
- **The client probe**: `attic.js`'s `thumb_missed(event)` is called on
  the `<img>`'s `error` — the one caller that *can* read a status, since
  an `<img>` cannot. A `204` is final (bake `no_thumb`); a `202` sleeps
  the door's `Retry-After` and asks again, doubled and capped at 20 s,
  up to `THUMB_PROBES = 8` (~90 s), then shows the glyph *for now* —
  never baked into `no_thumb` (the cell claims nothing about the file; a
  fresh mount of the view asks again). The bytes the probe fetches
  on the last ask are painted from an object URL, so the cell needs no
  second request after the build. The warm path is untouched: a built
  thumb is a `200` and no `error` ever fires, so there is no HEAD and no
  probe per cell (`Media.svelte`'s rule, kept).
- **Tests, red first**: `a_cold_grid_ask_comes_back_instead_of_holding`
  red on the unpatched tree (answered `200` after the build), green with
  the fix — `202`, an honest `Retry-After`, `no-store`, the build queued
  anyway, and the retry holding bytes;
  `a_failed_build_still_ends_as_no_thumb` keeps the glyph contract's final
  `204`; `web/apps/kurji/attic.test.js` pins the probe's four verdicts
  (`ready`/`none`/`waiting`/`failed`), that a `202` is never baked, and
  the backoff's floor and cap.

**Carried.**

- **The client's probe is bounded but not visibility-aware.** A cell whose
  element left the document or was scrolled away still spends its eight
  probes (each one a millisecond of a door that has nothing to build). The
  honest replacement is the socket: a finished build already broadcasts
  `media/{id}`, and `Media.svelte`'s upgrade path already acts on it — a
  grid cell keyed by b3 could subscribe the same way and drop the probe to
  one. Not done here: the grid's facts carry ids but the attic wing's rows
  are keyed by hash, and wiring the subscription is its own seam.
- **`Retry-After` is the planner's per-build eta, not queue-aware.** On a
  busy box the real wait is longer and the client's own backoff is what
  covers it. A queue-aware eta would need the in-flight slot count, which
  lives in the conversion service, not in `DB`.
- **`attic.rs` is past 2,300 lines**, ~300 of them this harness (test-only)
  in a behavior-carrying file already over the size bar. The next touch
  should split the doors' tests out; the harness goes with them.
- **`cargo clippy -p kurji` is not warning-free on this nightly** (the
  crate has pre-existing lints in `plan.rs`, `def.rs`, `attic.rs:450`, …);
  this change adds none. Worth a sweep of its own, not a rider on this fix.
- **A fresh worktree's web suite fails two cells** on missing generated
  fixtures (`invite.json`, `diffs.json` — written by the crates'
  `generate_js_fixtures` tests); the kurji JS tests
  are 17/17 green, `node --test` with the main checkout's `node_modules`
  linked in.

## The grid loads honestly: placeholders, right-size asks, a bounded flow (2026-09-23)

**Asked.** Scrolling a long view (1,085 tiles) is very slow, and as tiles
scroll in many first appear as one of two ugly states: a wall of the browser's
torn-image glyph with the truncated `alt` file name on each cell, and the same
inside the widest cells (a wide record's ~800×330 px cell, 2–3 per screen,
where the name is legible at the top-left over an empty dark box). The audit
pinned the mechanism: the browse cell was a bare
`<img class="t-thumb" src={thumb_href({blake3})} alt={fact_label(...)}>`
(`Room.svelte`), `thumb_href` sent **no `max`**, and the thumb door's wait
policy (`attic.rs`, landed 2026-09-21) read the *rung* as the ask's class —
`thumb_rung(max) < THUMB_MAX` → `Wait::Cell`, else `Wait::Viewer` — so a browse
cell took the viewer's hold (1–3 s in the dev profile) while the door's own
comment says a cell is "one of hundreds on the same six connections". Nothing
pre-warms the rung (`INITIAL_VERSIONS` built `2000_2`/`1000_2` then — the
image entry gained the tile's own `500_2` on 2026-09-25, closing the cold-derive
half, `docs/kurji_planner.md`'s pre-warm note; bulk ingest mints nothing), so
every tile's first look was a cold derive at the box's
~3.1–3.7 builds/s. **The thumb door's own `max=125_2` joined the same day**
(`attic::THUMB_SMALL`, the key a *field* cell asks) and the **facts door**
queues it for the ids a page is about to render (`attic::prewarm_thumbs`) — so
the attic cells' pre-warm half is closed too, and the rule below is about the
*wait*: a cold ask still comes back instead of holding. And the flow's
`shown_count` grew by 240 whenever the
scroller neared its bottom, so a full scroll ended with all 1,085 cells, their
observers and any mounted decodes in the DOM (`content-visibility: auto` keeps
off-screen cells out of paint only).

**Fixed — four rules, one per face of the defect.**

1. **The ask's class, not its rung, is the wait's own business**
   (`slepau/kurji/src/db/wait.rs`). `attic::thumb` is a *grid's* door: every
   ask it serves comes from a tile, a row, a mini, and its cold answer is
   `Wait::Cell` — queued (`202 + Retry-After`), never held, at every rung
   including the door's own 500 default. The viewer's own holds stay at
   `media_get`, and there they now read the ask too (`wait::media_wait`): a
   **grid rung** — the gallery's `500_2` and below, what every poster ask names
   (`web/common/utils/media.js`'s `POSTER_Q`) — queues; a look above it (the
   bare default's `2000_2`, a video stage's `1000_2`) is one picture a person
   opened and holds, exactly as it always did. *A grid cell never holds a
   connection; the viewer door is the only place a person waits on a build.*
2. **A cell asks the rung its box lands on** (`web/apps/kurji/attic.js`'s
   `thumb_need`/`thumb_max`). The ask names the side of the square with the
   cell's own measured area at the screen's density, snapped **down** the
   planner's ladder and capped at the door's own `THUMB_MAX`: a 170px phone row
   asks a `250` build where the door's default made every cell wait on `500²`;
   a 270px desktop row asks `500`; the field's 34–46px cells ask `125`
   (`THUMB_SMALL`'s own rung — `thumb_max(46, 46, 2)` comes out `125`). Every
   rung is one the door's own doc already names (`125_2`, `250_2`, `500_2`),
   and none is above what the door built before. The numbers behind "smallest
   honest rung": a cold `500_2` of a 4032×3024 phone JPEG measured 4.58 s
   before the dev-profile decode fix and 1.14 s after, with the *decode*
   (2.95 s) dominating the resample+encode (1.46 s) — so a smaller rung buys
   the resample, not the decode. `125` on a 540-pixel look would be an
   upscale (the K17 mush, inverted); the cell's own area at DPR 2 is the
   smallest rung that is not a lie about the pixels.
3. **The browser never paints a state** (`web/apps/kurji/Thumb.svelte`). The
   attic cell's picture is no longer an `<img src={door URL}>`: `thumb_probe`
   (pure, `attic.js`) fetches, reads the status, and only a `200` becomes an
   `<img>` — from an object URL, `alt=""`, so no torn glyph and no
   `alt`-as-message can ever paint. The field's dense cells keep their own
   `<img>` (their rung is `THUMB_SMALL`'s `125`, and `thumb_missed` hides a
   failed ask while it finds out which nothing it is) and drop the `alt` for
   the same reason: a cell's name is its tooltip, never a failure message.
   `202` is *coming*, `204` is *no thumb*,
   `404` is *gone*, anything else is a refusal; the probe honours the door's
   `Retry-After` exactly (no doubling), bounded by `THUMB_PROBES = 45` asks
   and a 90 s clock, and never spins. The component renders **no box of its
   own** (`{#if url}<img>` and nothing else) — the placeholder is form, not
   extra nodes: the member's kind glyph (already in the cell) plus the near
   wrapper's `::before` running the house's arrival sweep (transform only,
   1.6 s, reduced-motion refused), and terminal is tone — a `204` is the glyph
   *still*, a `404` empties the cell, a refusal shades it. One `Map` per room
   holds the states (`Room.svelte`), so a state change is a class toggle, not
   a re-mount. The counter wing follows the same rule through `Media.svelte`'s
   grid placeholder: the word `deriving…` became the sweep, and the field's
   34–46px cells stay *still* (`:global(.field) … { animation: none }`) —
   hundreds of tiny sweeps are noise and paint for nothing, and the field says
   its state in the head line.
4. **The browse flow stops growing without bound** (`web/apps/kurji/lens.js`'s
   `flow_step`, pure; `Room.svelte`'s `recycle_flow`). The window still grows
   by `FLOW_STEP` when the scroller nears the bottom (the feel the flow always
   had); the rows that leave the top now collapse into the flow's own
   `padding-top` — exactly their measured height — and are mounted again,
   newest block first, when the hand comes back. The spacer is *size-neutral*,
   so a tile that stays mounted never moves (the "no jumping" half), and the
   cut is on row boundaries (justified rows re-justify if split). The
   observers, the decodes and the DOM go with the cells.

**Measured.** *Node, the window's own arithmetic* (`lens.test.js`'s
simulation of a 1,085-tile flow at the desktop pitch, 6 a row, 1000px
viewport): the mounted set peaks at **306 cells** (head `46,854px` in 94
measured blocks) against 1,085 unwindowed; the worst moment is at the first
screen-and-a-half, where the window is 240 (`FLOW_STEP`) + the visible rows,
and it *stops following the library there* — 10× the corpus would still mount
~306. Tile 600's own y is asserted unchanged at every step, and the growth
still reaches `TOTAL`. *Rust, the ask's own shape* (the two new cells, red
first): `ends::a_grid_rung_ask_queues_where_a_stage_look_holds` — the `500_2`
ask answered `202` in ~1 ms where the unpatched tree answered `200` after
holding the build; the `2000_2` stage ask still holds and answers `200` with
bytes. `attic::a_grid_ask_at_the_galleries_rung_queues_too` — the door's own
default (no `max`) `202`s and queues. *DOM*: **0 added nodes per cell**; the
attic wing's placeholder is the cell's existing glyph and two pseudo-elements,
the picture path is at most the one `<img>` it always was, and the counter
wing's placeholder is `Media`'s existing `.place` div (its word retired). Not
measured here: frame-time in a real browser (the brief forbids booting one;
this box's dev stack is the owner's), so the animation's cost is stated as
technique — `transform` only, gated on `Near`'s latch, off-screen cells
skipped by `content-visibility` — not as a number.

**What a person sees on a cold scroll, in words.** The grid fills with
tiles, not holes: each cell shows the kind's glyph (a film clapper, a photo,
a page), and the cold ones wear a slow band of light across them — that is
"coming", and it is the only thing moving. As the box's queue drains
(~3.1–3.7 builds/s, so a 1,085-record library is ~5 minutes of fills), each
band stops and the picture fades in over the glyph, one tile at a time, in
queue order. Nothing the browser paints can appear: no torn glyph, no file
name as a failure. A file the door has nothing for (a `204`) keeps the glyph,
still and quiet; a record whose bytes are gone (`404`) darkens, and its
tooltip says so; a refused ask dims more shallowly, and a fresh look (scroll
away, back) asks again. The scrollbar stops growing past a window: 1,085
tiles, ~306 mounted, and the scroll itself is the flow you had — no jumps, no
re-asks of a settled tile.

**The known flake: verdict.** `attic::tests::a_cold_grid_ask_comes_back_instead_of_holding`
lives on this seam, and it was the *test*, not the door. Its first-ask
assertions are deterministic (`Wait::Cell` sheds at `eta > 0`, and every raster
predicts 2 s), so the failure had to be in the retry helper: it re-asked every
25 ms, and each `202` queues a build (merged, but still a queue entry), so
under a full suite's load the last of its own merged re-asks could still be in
the queue at `tasks_len() == 0`, and a starved per-test conversion service
could outlast the 400 × 25 ms (10 s) budget. The helper now re-asks on the
door's own `Retry-After` (the client's rule) with a 60 s wall clock, and the
queue is allowed to drain before the last assertion — the seam's contract (a
cold grid ask comes back, the build is queued, the retry is the picture) is
asserted unchanged.

**Two cells that read the old hold.**
`attic::tests::a_kept_thumb_derives_on_demand_and_caches` and
`the_grids_look_is_its_own_far_lighter_rung` each asked the door once and read
`200`. Both now come back on the door's own `Retry-After` (the same
`thumb_after_build` the cells above use), and the shared `drained` lets the
service take the poll loops' merged re-asks off the queue before their
`tasks_len` assertions. Their subjects are unchanged — derive on demand and
cache, and the `125`-vs-`500` byte ratio.

**Carried.**

- **No warmer, by the owner's ruling.** Import CPU is never spent pre-building
  rungs: imports can be millions of files, and 3.1–3.7 builds/s is the box's
  own rate — this wave makes the wait honest and non-blocking, never shorter.
  (If a heuristic is ever wanted it is the smallest rung only, never a page or
  a ladder; named here, not built.)
- **The client's probe is still bounded but not visibility-aware.** A `Thumb`
  that unmounts mid-wait aborts its fetch (`AbortController`), but a mounted
  cell's probe still spends its budget while the queue drains. The socket's
  `media/{id}` broadcast is the honest replacement — a cell keyed by b3 could
  stop probing on the build's own announcement — and it is its own seam (the
  attic rows are keyed by hash, the counter's by id).
- **The media door's grid line is a rung, not a flag.** It reads the ask's
  `max` (the gallery's `500_2` and below queue); a future grid look that
  legitimately wants a 1000 rung would hold. The honest fix then is an
  explicit ask class, the way the wait itself is per-ask; the rung is what
  every current grid ask names.
- **The browse window's scene reset re-mounts.** A new question (or a fresh
  snapshot for the same one) resets the window to the top, so a scroll deep in
  a long view mounts the rows above it again — size-neutral, invisible, and
  the DOM cost is one re-mount of the window, not of the library.
- **`attic.rs` is past 2,400 lines.** Still true (the 2026-09-21 entry said
  it); this wave adds a cell and its harness only.

**Gates.** `node --test "common/**/*.test.js" "apps/**/*.test.js"
lint_islands.test.js` — 1,262 tests (baseline 1,248 + 14 new), 0 fail;
`cargo fmt --all --check`; `agent test kurji`; `agent guards`; `agent atlas
check`. Red first, both sides: the client's new cells failed on the unpatched
modules (no `THUMB_BUDGET_MS`/`FLOW_STEP` — the exports the tests name), and
the two Rust cells failed with `left: 200, right: 202` — the held connection
the entry above describes.

## The load-flaky tail (2026-09-25)

`docs/timeline.md` §2 names the tail; the 2026-09-25 runs on `0be192d3`
added two cells, each green alone and red only beside the suite:

- `slepau/talebox/tests/it/lanli.rs::the_attic_reads_organized_without_a_byte_fetched`
  — red at its own 120 s settle (`SETTLE`) under the suite's load, green
  alone; #269's measurement.
- `slepau/samn/src/socket.rs::socket::tests::views_nodes_single` — the cell
  seeds one limb for node 16 through the test-log DB
  (`common::test_env::log_db`) and reads the node view straight back.
  `slepau/samn/src/views.rs`'s `node_previews` dropoff keeps a lone record
  with certainty only while the read lands in the seed's own wall-clock
  second; one second on, it survives with ~1 % luck. Green alone; under
  the suite's load the seed/read gap is usually past that second, and it
  reads red — #289's and #287's runs.

Neither is classified further: both were measured red under load and green
alone.
