# The matrix — synthetic scenarios, one entry point, three floors

Status: **floors A and C are live behind the one entry point (swept
2026-09-21).** Floor A lives in `slepau/talebox/src/fed/tests/matrix.rs` — a
module of its own so `test matrix` can name it — with the mesh builder, the
invariants checker, and the fork / poison-pill / epoch-chasm / firehose /
watcher-lag cells; floor C is the `#[ignore]`d soak at the bottom of the same
file. The conn driver landed beside it
(`slepau/talebox/src/fed/tests/conn_driver.rs`): the real `client::conn` core
against real in-process chunk doors — real websocket upgrade, real brotli,
real token auth, no test seam — with `roaming_journal` and `watcher_lag`'s
socket half as its first cells, both under `test matrix`. All of floor B is
still plans. This doc is the catalog and the map; it is the sibling of
docs/net_testing.md and docs/app_testing.md and assumes docs/testing.md's
doctrine throughout.

Hunt cells live with their planes: `slepau/talebox/src/fed/tests/blind.rs`
(doc/head/wire), `slepau/talebox/src/blob/tests/blind.rs` (bytes),
`slepau/talebox/src/fed/tests/conn_blind.rs` (the conn driver),
`slepau/talebox/tests/it/tavla_blind.rs` (tavla). A failing cell is the
deliverable, never weakened.

The day-one cells — three confirmed bugs, fixed red-first against the pinned cells:

- **The authorization hole (serious) — RESOLVED.** A head's signer must be
  *entitled* to its dataset: the effective `write` names it (`Doc::owner_of`),
  never a name prefix, and ownership travels as data (`Doc::owner_maps` →
  `Heads::bind_owners`). Witness:
  `a_head_for_anothers_dataset_is_refused_however_enrolled_the_signer`.
- **The fork silence — RESOLVED.** Beacons carry a digest of the signed doc;
  equal epoch + different digest is a fork, and the lower digest wins the same
  on every box (`fence_by_delivery`; `Fed::accept` refuses the loser).
  Witness: `two_roots_signing_the_same_epoch_converge_deterministically`.
- **The ceiling wedge — RESOLVED.** The top half of the sequence space is
  reserved (`pool::head::SEQ_CEILING`): a head past it is refused at accept
  and never believed on disk, so a `high.json` there is provably corrupt and
  heals on read. Witness:
  `a_poison_head_at_the_ceiling_is_refused_and_a_wedged_high_water_heals`.

The **first blind hunt** (`fed/tests/blind.rs`) paid three more, all confirmed
bugs, fixed red-first: **the name off its key** — `Doc::check` refuses a node
whose name isn't `Doc::node_name(&node_pk)`
(`a_doc_naming_a_node_off_its_key_never_takes_force`); **the immortal
enrollment** — applying a doc goes through `Heads::enroll_exactly`, exactly
the doc's keys plus the box's own, through every door
(`a_node_removed_from_the_doc_loses_its_say_but_its_history_stands`); **the
undead session** — a session closes itself when the doc no longer names its
peer, name *and* key
(`a_peer_removed_from_the_doc_does_not_keep_its_live_session`).

The **second blind hunt** (`blob/tests/blind.rs`, the bytes plane) confirmed
thirteen promises green and caught **the dropped doc at the door — RESOLVED**:
`web::serve` read the doc only off the fed node layer, so a door built without
a wire routed against `None` while its blob plane held the doc; it now falls
back to the blob plane's doc/me. Witness:
`a_client_facing_blob_get_redirects_to_a_member_holder`.

The **third blind hunt** (`fed/tests/conn_blind.rs`, the offline/journal plane
over `conn_driver`) confirmed eight promises green and caught four, all in the
client core and its socket loop:

- **Online before the doorman answers — RESOLVED.** Online is reported once
  the whoami probe resolves as somebody (or immediately for a session that
  isn't probing). Witnesses:
  `a_garbage_token_signs_you_out_and_the_journal_waits`,
  `an_expired_token_is_a_sign_out_not_a_spinner`,
  `a_revoked_users_dial_is_refused_but_their_words_survive`.
- **A revoked session that keeps writing — RESOLVED.** The incoming-message
  arm now runs the same `opts.valid` check the 20 s ping tick ran. Pins
  promise 17. Witness: `a_revoked_user_writes_no_more_even_on_a_live_socket`.
- **A restart that badges nothing — RESOLVED.** `run()` publishes the
  journal's pending state once at startup, before the connect loop. Witness:
  `the_queue_survives_a_restart_and_says_so_before_anyone_asks_the_node`.
- **A remint that never drains — RESOLVED.** `remint()` now sets `draining`
  itself. Witness: `a_taken_id_is_reminted_and_both_notes_survive`.

**A fifth bug, found by accident — and the most serious.**
`common::utils::wait_terminate()` registered its signal handlers only when
first polled, while callers awaited it after their listeners had bound — an
early SIGTERM killed a box with accepted writes unsaved. Fixed by
`terminate_signal()`, a plain `fn` registering at the call; all three callers
take the future eagerly. Second time a full-suite-only flake was a real
concurrency bug: treat it as a lead, not a retry target.

## Why

A seam plus paused time turns a bug class from "found by a human in a
multi-minute lane, if ever" into "found by a seeded test in milliseconds" —
the weather work proved it twice in one week. The matrix spans the
*dimensions* scenarios live in, with invariants at quiescence, so combinations
nobody named get rolled anyway; but only where a ticket costs milliseconds,
hence one *entry point* over three floors.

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

The soak prints every roll's coordinates and elapsed seconds before running
it, so a wedge and the ordinary bill are distinguishable; a failing cell
prints its full coordinates. `--cell <name>` refuses with the catalog's own
words (`floor B isn't built yet — no cell '($cell)' to run`): a floor B cell
name is a plan, not a lie.

## The dimensions

| axis | values | machinery |
|---|---|---|
| topology | N boxes; pair, triangle, star, chain; per-box `addrs` or NAT'd | `mesh(seats, epoch)`, `Road` registry connector — built |
| membership | 1 or 2 root-capable boxes; join/leave mid-cell | `Seat.root` — built; join ceremony as an op — planned |
| weather | per link, per direction, `Sky` schedules, seeded | built (instrument 1) |
| drivers | fed ops (seal, sign, pen move); client conn loops (journaled writes, drains); headless client / app shell / dacru mount / uploader / watcher | fed ops and the conn driver (`slepau/talebox/src/fed/tests/conn_driver.rs`) built; the rest are floor B |
| faults beyond weather | crash points (seeded SIGKILL mid-write), ENOSPC, clock skew, version skew, real rate limits | all planned; clock skew waits on the `test_clock` seam |
| scale | op counts, dataset counts, watcher counts; `--load` on floor B for by-hand capacity runs | planned |
| invariants | same doc epoch everywhere; per-dataset high-water agreement; journal drains exactly once; no rollback below high-water; pen exclusivity | `converged(nodes, datasets, seed)` — built for the first two; the rest land with their drivers |

## The catalog — floor A

| cell | pins | status |
|---|---|---|
| `fork_two_roots` | equal-epoch divergent docs converge deterministically (lower digest wins); a later single-signed epoch heals | **built** — `two_roots_signing_the_same_epoch_converge_deterministically` |
| `poison_pill` | non-owner forged head refused by ownership; the ceiling band refused, a wedged high-water self-heals, blast radius held | **built** — `a_poison_head_at_the_ceiling_is_refused_and_a_wedged_high_water_heals` |
| `epoch_chasm` | a 50-epoch gap closes in one fence, no chain replay; late (lower) docs refused | **built** |
| `firehose_logic` | writers at A and C, many datasets, hundreds of seals under storm → exactly the final seq everywhere | **built** — 2 datasets × 4 rounds per writer; `--soak` rolls 2–8 × 5–25 |
| `roaming_journal` | a conn client queues against A, drains against C; op-id idempotence across doors (chunk's `OpRing` + the D3 carried-head window over the real fed wire) | **built** — `a_journal_queued_at_one_door_drains_at_its_successor_exactly_once` |
| `watcher_lag` | a slow subscriber against a fast writer: lag skips the oldest with a warning, never a disconnect — heads/docs repaired by the next beacon, pings lost finally | **built** — the transport and the client-facing `handle_socket` lag (`a_client_that_lags_the_fanout_loses_pings_but_never_its_socket`) |
| `redrain_past_the_ring` | a write acked but not yet sealed when the phone died goes again on reconnect, after chunk's dedupe ring forgot it (`RING_SIZE` = `AWAITING_MAX` = 256; CLIENT-7) — it must land nowhere new | **built** (2026-09-07) — `a_create_the_ring_forgot_goes_again_and_makes_no_second_note`; the stale-base copy was fixed by `DB::fast_forward` (`a_stale_base_carrying_the_current_words_is_not_a_conflict`) |
| `staged_reunion` | non-owner staged write while parted + owner edit of the same resource → merge/conflict copy, never silent loss | wants stage + chunk in the harness; walkthrough 3's pending leg |
| `engine_convergence` | one dataset, two in-process boxes: the op-logs union and both folds agree; one concurrent edit converges to identical state plus exactly one conflict copy in either delivery order | **built** — `a_partitioned_pair_converges_to_identical_state_and_one_conflict_copy` |
| `chunk_fold` | two in-process boxes, one chunk dataset: concurrent edits union to identical rows and exactly one conflict copy; deletes are tombstones; eight seeds of interleavings fold to one state | **built** — `matrix::chunk::a_partitioned_pair_converges_to_one_state_and_one_conflict_copy`, plus `arbitrary_interleavings_fold_to_one_state` |
| `auth_roster_fold` | a roster fact unions to the other box and folds identically; a box-signed session dies with the key's epoch; a revocation travels, a replay is a no-op | **built** — `matrix::auth::a_roster_folds_identically_on_both_boxes_and_a_revocation_travels`; the live receiver is the named gap |
| `address_moves` | a record seed points at a dead address and the signed reach card carries the live one; the wire forms while the epoch and the root's signature do not move | **built** — `matrix::discovery::address_moves` |
| `marks_gate_the_trim` | a checkpoint drops each author's facts only down to what every live peer's seal covers; a peer with no believable head withholds all; a drop never lowers a mark | **built** — `matrix::marks::marks_gate_the_trim`, `spine::tests::marks_gate_the_trim`, `pool::tests::the_live_floor_is_the_minimum_every_head_names` |
| `clock_skew` | a box ±hours; aging and freshness under skew | waits on the `test_clock` seam |

## The catalog — floor B

Fixed profiles, a handful of cells, each chosen because it adds stack reality
floor A rightfully mocks — never breadth. All still plans; the expected color
on arrival:

- `half_open_recovery` — the dialer against `silent` through real
  `CONNECT_SECS` and back (net_testing's open check, absorbed): green.
- `ping_vs_proxy` — the 20 s ping vs nginx's proxy timeouts under storm
  latency, an nginx claim untestable elsewhere: unknown.
- `media_firehose` — upload burst (images + video) at A, watcher at C:
  exactly-once acks, conversion queue drains, seen bytes serve: **red** — the
  cross-node view ping is a named gap (testing.md), and this cell makes it an
  assertion.
- `rate_limited_drain` — the drain against real `RATE_LIMIT` settings: 429
  must pace, not strand and not hot-loop: likely red.
- `crash_points` — seeded SIGKILL mid-seal / mid-journal-append /
  mid-doc-accept, restart, invariants; a client restored from an old journal
  replays without double-apply: unknown.
- `version_skew` — box N vs N+1 on one wire; an update wave rolling during a
  silent link: unknown.
- `fuse_driver` — dacru mount as a writer under weather; an editor against a
  stalled mount: dacru has no harness at all today.
- `full_house` — dozens of sockets on one box; a `close_for_users` storm
  during a pen move: unknown.

Floor B needs: `fed.nu` generalized from fixed north/south/pi to N boxes,
per-link `tcima` shims (the config already takes multiple links), and driver
steps for client_headless / app_headless / dacru.

## Who asserts what

**The blind rule (AGENTS.md) governs authorship here.** New hunt cells are
written by an author holding only the contract — docs, promises.toml, public
signatures, harness helpers — never the implementation. An author who has read
`accept_locked` can only re-derive `accept_locked`; only the fixer reads
source, and only once a cell is red.

docs/testing.md's rule, unchanged: a claim belongs to the cheapest harness
that can make it honestly. The matrix adds no fourth harness — it is a
*coordinate system* over the existing ones. Floor A is the weathered lib suite
grown wider; floor B cells are `test fed`/`test app`-shaped lanes with names;
floor C is the soak. Anything a floor B cell proves that floor A could have
proven gets moved down.

## Build order

| step | what | status |
|---|---|---|
| 1 | floor A scaffolding (`mesh`, `converged`) + fork / poison / chasm cells | **done** — three findings pinned |
| 2 | design decisions on the findings, then fixes red-first against the pinned cells | **done** — cells renamed to the new promises |
| 3 | `firehose_logic`; `test matrix` in nu (floor A names + `--soak`) | **done** |
| 4 | conn driver into floor A: the real `client::conn` core against a real in-process chunk socket — unlocks `roaming_journal` and `watcher_lag`'s socket half | **done** — deliberately *not* through `TestConnector` (unreachable from talebox, and honestly so): the core's default `connect` dials a loopback listener, real upgrade and all |
| 4b | third blind hunt over the conn driver: offline.md's journal/drain/revocation promises over the real wire | **done** — 14 cells, 4 confirmed bugs, all fixed red-first |
| 5 | floor B: `fed.nu` N-node + per-link weather + drivers; first cells `half_open_recovery`, `ping_vs_proxy`, `media_firehose`, `rate_limited_drain` | the real lane work |
| 6 | `crash_points`, `version_skew`, `fuse_driver`, `full_house`, `staged_reunion`, `clock_skew` | as findings and seams allow |

## Honest limits (named, per house rule)

- **Paused time still leaks wall-clock aging** (`pool::now_secs`,
  `PEER_DOWN_SECS`) — the `clock_skew` cell waits on the `test_clock` seam
  rather than pretending.
- **Load numbers are not a gate.** Floor B's `--load` runs are by-hand; a
  flaking gate is an unused gate.
- **The browser/webview is not in the matrix** — pixels and webview realities
  stay with docs/app_testing.md's lanes 2–3.
- **FUSE and the kernel are floor B only** — a stalled mount cannot be mocked
  honestly in-process.
- **Seeds reproduce with high probability, not certainty** — tokio's
  scheduler; the promotion convention is the mitigation.
- **A seal that rides the wire costs ≈80 ms of real time** (measured; linear
  in seal count). Floor A cells are sized to that budget; bulk coordinates
  belong to the soak.
- **The conn-driver cells run in real time, not paused** — a paused clock
  auto-advances when the runtime is idle, racing real TCP readiness; loopback
  keeps them cheap (all three ≈2 s together).
- **Chunk's `Conf` is process-global**, so in-process doors share one
  sealed-sequence watch and nothing in the driver seals: only the seal leg
  that clears a tail for real stays with floor B's `crash_points` (the
  awaiting-durable redrain is pinned on floor A by `redrain_past_the_ring`
  since 2026-09-07). The pocket's `union/registers` leg needs the one global
  pool and the plane's gossip, so it is pinned with fakes in `client` and for
  real on floor B; the D3 window itself does ride the real fed wire in
  `roaming_journal`.

## The anchor blind hunt (2026-08-31)

Three fresh authors, one cell file each, contract-only (`anchor.md`,
`lanli.md`, `dacru.md`, `promises.toml`, `offline.md`, `talebox_plan.md` + the
`node` harness): `anchor_blind_ingest.rs` (17 cells), `_filing.rs` (17),
`_progra.rs` (13). **45 GREEN, 2 RED** — both confirmed bugs against the seam
census, fixed red-first.

- **Receipts never converged.** The promised receipt (immutable blob + a tree
  entry under `hosts/<host>/.receipts/` + a vreji event) lived only in dacru's
  local data dir; `dacru ingest` now converges it after the send
  (content-keyed blob, upserted entry), best-effort — a failed convergence
  warns and the next run heals it.
- **The faithful mirror dropped symlinks.** dacru's walk sent nothing for a
  symlink; the link's *name* now rides the manifest as a `symlink` entry (its
  target stays in the receipt), and two tests that had pinned the dropping
  behavior were flipped.
- **Follow-through:** lanli's sweep treats exactly `hosts/<host>/.receipts/`
  as machine matter — walked for hashes, kept out of every listing, view and
  facet; only that corner, so a dot-named folder a user ingests on purpose
  files like anything else.
- **Named untestable through the public surface:** kill-9 mid-ingest
  determinism (the white-box `ingest` suite is the gate), the type-level
  `shared`-on-`kept` wall, boot-speed/no-sweep claims, GC grace, vreji legs on
  standalone services, EXIF-beats-name, tier-3 embedding promises, "pushes
  serialize at the owner".
- Two author-side wrong expectations were fixed as author bugs, never by
  weakening a doc assertion: proposal rows carry no `b3` field, and a missing
  facet key answers honest ENOENT.

### The librarian re-hunted (2026-09-05)

The groups design retired the tiers, and `anchor_blind_filing.rs`'s 17 cells
encoded them — 11 red on the rename alone. Re-authored blind and grown by six
cells: 24 cells, **21 GREEN, 3 RED**. Two lessons were pinned in the harness
rather than the doc: the librarian probes `GET /v1/models` before every pass
(not a model call), and boot runs two passes, so a budget is asserted as the
per-pass wall the meter reports.

- **A `leave` at depth two under `hosts/` unfiles silently (RED).** §Judgment
  promises a yes/no card that covers nothing until yes; observed one judgment
  folding the machine's root with its subtree. Witness:
  `a_leave_near_a_machines_root_is_a_yes_no_card_that_covers_nothing_until_yes`.
- **Stampless drops chain by the phone's rule, not the drop's (RED).** Three
  stampless singles a minute apart judged as ONE pile, where §Groups gives
  stampless drops the `GROUP_GAP_SECS` clause and only stamped one-file drops
  `SINGLE_GAP_SECS`; the fixer decides which side is wrong. Witness:
  `a_stampless_drop_a_minute_apart_is_two_groups`.
- **A dismissal never reaches a prompt; a nudge does not re-judge a standing
  judgment (RED).** After a dismiss, two sweeps and a nudge the box saw no
  further judgment — the card stays closed but the model is never told the
  person said no. Witness:
  `a_dismissed_card_is_not_re_asked_after_a_re_judgment`.
- **Named, not asserted:** `by-date/` still fell back to an mtime against the
  doc's refusals; `LISTING_CAP` was named by the doc but not a config knob
  (the default of 200 holds); a `JUDGE_BUDGET` of zero still probed
  `/v1/models` each pass.

#### The render layer, hunted fresh (2026-09-08)

Phase 7 reshaped the librarian into a placard-writer and stood views up beside
it, so the gate asked for a hunt the reshape had to *earn*: a fresh agent, the
docs + `promises.toml` + the harness, and a fence around every source file the
phase touched — including this branch's own `git log`.
`anchor_blind_views.rs`, 19 cells: **15 green, 4 red** — all four real bugs,
fixed red-first the same day.

- **A view with a meaning filter answered nothing at all** — `db/views.rs`'s
  `lanli_ask` used a **blocking** `reqwest` client inside an async handler
  under a held `db.read()`: debug panics, and in release it quietly blocks a
  runtime worker with the DB lock in hand. Fixed by asking over an async
  client *before any lock is taken*.
- **Nothing in the system ever wrote a `label` told** — `POST /correct`
  accepted a `label` and silently discarded it; worst on a box with **no
  model**.
- **The attic's refusal was a 500 with an empty body** — a refusal is not a
  crash, so `DbError::Refused` now exists: a 403 whose whole body is the
  sentence.
- **`GET /told` never answered an author their own words** — it answered `[]`
  without a `?b3=`, so nothing could discover the id `DELETE /told/{id}`
  wants; it is a table now.
- Four things with no cell, reported because an ambiguity in a settled doc is
  its own bug: the starter set's middle member was named "people" in
  `docs/kurji.md` and "added by hand" elsewhere; starters minted only on `GET
  /views`; `GET /kurji/timeline` was counter-only while the doc called
  `by-date` "just a view over everything" (the door was killed 2026-09-26;
  the `timeline` starter is the view over everything); every dacru-ingested
  record carried `name: ""` (no `filename=` in the multipart frame) —
  located, out of scope, left named.
- **Still untestable through the public surface:** the mount half of seam 4
  (needs a real FUSE mount) and `fs.rs`'s syscall dispatch.

#### Reconciled against the shelves design (2026-09-06)

The three reds were fixed red-first that morning; that evening `075f577e`
rewrote `docs/lanli.md` into the shelves design, so the cells were re-read
against the new contract:

- **Root-leave guard: cell retired.** The shelves doc retires the promise
  itself ("nothing files now, so nothing can unfile"); the replacement is
  annotation-over-placement plus visibility, all seam 1–2 gates. The guard
  code stands until seam 2 pays it down, gated in-crate, and a note marks
  where the cell sat.
- **Stampless chains: promise stands, cell stands.** §Groups keeps both chain
  clauses word for word; the 09-05 fix carries over. Green as written.
- **Dismissal memory: half retired, half re-authored.** The answers state
  machine dies with the card economy, so the dismissal legs go with it; the
  answer-texts-into-told leg was pinned green by
  `an_answer_with_no_date_closes_a_question`, since retired with the `ask`
  verdict. The nudge promise survives verbatim and is re-authored as
  `a_nudge_re_reads_the_group_as_it_stands_and_the_cache_prices_it`. Green.
- The named-not-asserted trio, each asserted or made true: by-date's mtime
  fallback (the doc decided, the code lied, fixed — an undated content earns
  no `date/` key; `a_name_date_beats_mtime_in_by_date` asserts the absence);
  `LISTING_CAP` is a knob now (`judge::listing_cap`); a budget of zero touches
  nothing (`a_budget_of_zero_means_zero_calls` asserts ZERO requests, probes
  included).
- One flake stabilized, reported not hidden: `a_nudged_group_is_judged_first`
  now allows exactly one in-flight judgment of slack, the front-of-queue
  promise still asserted. The suite stands at 22 cells, all green.

## The first real watch (2026-09-09)

Not a hunt: field notes. The first real end-to-end rehearsal of the dacru →
kurji ingest pipeline — `dacru watch` on a home directory — filed the day it
was found, fixed over a four-commit plan.

- **An oversized blob rides alone into a wall it can never pass — fixed.** A
  blob past `MAX_BYTES` (128 MiB) got a request of its own against nginx's
  200M and axum's 200 MiB caps, so it 413'd every attempt; from pass 2 on zero
  bytes crossed for that folder. `client::batch::plan` now partitions anything
  past one request onto the sliced door. Witness:
  `the_plan_sends_the_big_ones_to_the_sliced_door`.
- **A mid-send 4xx aborts before the tree files — content lands nameless, the
  folder invisible — fix in flight.**
- **The watch loop retries a hopeless request identically every 60 s,
  expensively, and status lies — fix in flight.** No backoff, no latch; each
  pass re-read the whole oversized file (~1.8 GB) twice until slicing bounded
  it. `bump_status` stamps `last_sync` even when a folder failed; `watch
  --once` exits 0 on failure; the 413 lands nowhere durable; `sent=` counts
  planned, not crossed.
- **`receipt.txt` refusal lines are wiped by the next pass — fix in flight.**
  The write truncates where the refusal path appends.
- **The progra bundle door is dead through nginx and buffers bundles ×3 —
  fixed.** No `max_body` meant nginx's 1 MiB default; the handler took `Bytes`
  whole and hop 3 hit kurji's 100 MiB media cap. Fixed: `max_body = "200M"` on
  every flavor and one refcounted buffer (×3 → ×1). >200M bundles still take
  the old rungs, receipted — no sliced lane for bundles, deliberately.
- **`media_post`'s handler cap (100 MiB) contradicts the plane's 200M —
  fixed.** One number, `200 * MB`, its comment naming `config/routes.toml`'s
  `max_body` as what it must match; the mid-stream check stays the no-nginx
  ceiling.
- **nginx spooled every upload to disk before kurji saw a byte — fixed.**
  `proxy_request_buffering off` rides the rendered `sites/media.part` on every
  flavor; a chunked body falls back to the spool, which is nginx being
  careful.
- **Live application databases ride the ingest and will churn the pool —
  open.** Candidate: a `named-app-state` rules rung (receipted like caches) or
  a per-watch exclude.
- **`rehearse` should warn when "would save" exceeds the node's free space —
  open.** Ingest is a copy, not a move, plus thumbnail costs on the node.

## The engine spike (2026-09-11)

Wave 2 of `docs/family_implementation.md` — one agent, one write set, the
fold's purity put to the question the whole replication design rests on
(`docs/replication.md`, "The fold must be a pure function"); if it could not
be pure, report it and let `write` stay one box everywhere.

**Verdict: YES — the fold is a pure function of the fact set.**
`fed::tests::matrix::a_partitioned_pair_converges_to_identical_state_and_one_conflict_copy`
runs two in-process boxes, paused time, no socket, in both delivery orders:
the concurrent edit lands as exactly one conflict copy derived from the losing
op, and both runs' state is identical, so delivery order is not part of the
answer. Mechanism: `common::spine`'s `Fact`/`Fold`, `client::union`'s
`Carried`/`Cargo` generic over payload, and the pool's seal carrying the
fold's per-author marks; evidence: `spine::facts`/`spine::notes` and the mark
units in `pool`, `test matrix` green at ~13 s.

What the spike **did not** settle, filed as contract gaps rather than fixed around:

- **Marks as counts, and the ack sentence counts can't carry.** Marks must be
  comparable and op ids are unordered proquints, so this build's mark is a
  count: it can refuse a rewind and feed GC, but it cannot clear a specific
  entry off a carrier's queue. D3's `Applied` window remains the only by-name
  ack (pinned in
  `client/src/pocket.rs:the_applied_set_reads_back_off_a_carried_head`).
  Either the docs stop promising ack-by-mark, or facts grow an author-local
  counter; named, deliberately not decided in a spike.
- **Marks are `~marks` inside the applied map, not a `Head` field** — a
  sibling Rust field would break seven `Head { ..
  }` literals outside the wave's write set. The ops window stays byte-for-byte where it was; `HEAD_FORMAT_MARKS = 3`
  makes the new heads refuse by version to old builds; `HighWater.marks` is
  real in `high.json`.
- **The log is the truth, but the front is still trimmed.**
  `oplog_trim`/`checkpoint_at` dropped the oldest entries and a legacy
  savefile import writes rows with no facts — under replication both are
  GC/migration questions only the union of live marks may authorize. **Amended
  2026-09-11 (C3):** `checkpoint_at` records a base and trims nothing,
  `Spine::oplog_trim_marks` is the one gate, and a restored spine seeds its
  marks from the head, so its next seal is not refused as its own rewind; a
  legacy savefile's pre-log rows remain the named gap. **Residual, closed
  2026-09-22:** kurji grew `fold_over` (`slepau/kurji/src/db/fold.rs`), so its
  media-history trim drops behind a base —
  `the_trim_drops_the_folded_prefix_once_a_base_covers_it` in
  `slepau/kurji/src/db/spine.rs`; a disk-pressure trim is owed to the bytes
  wave.
- **W6's live leg — fixed 2026-09-11 (the floor's silence rule).** "No wire,
  no peers" had read as *no proof needed*, so a member box's first seal
  dropped its whole log; the floor now follows `docs/replication.md`'s GC
  sentence: `None` only with **no record in force**.
  `slepau/talebox/tests/it/join_ceremony.rs:a_join_posted_at_south_is_approved_at_north`
  is un-ignored and green (26.8 s). The snapshot road landed the same day: the
  checkpoint's `Data` is the fold's base (`Spine::BASE`), `Fold::fold_over`
  folds a surviving tail onto it, and cells `trim_keeps_the_fold`,
  `a_trimmed_spine_still_folds_the_roster`,
  `the_fold_after_a_trim_is_the_fold_of_the_whole`,
  `a_restored_spine_reports_the_heads_marks`, `a_base_caps_the_trim`,
  `a_trim_without_a_base_drops_nothing` pin it.
- **A restored box sealed below its own head — fixed 2026-09-11 (the review's
  Q2).** Every spine service now takes its head's marks through
  `ladder_with_marks` and seeds them, pinned per service by
  `a_restored_box_seals_over_the_head_it_came_from`.
- **A restricted reserved key.** Author names are `[a-z0-9_]`, so none
  collides with `~marks`; the invariant is named in `pool::head`.

## The tavla blind hunt (2026-09-16)

Phase P2 of `docs/tavla.md` §9, under AGENTS.md's blind rule: a fresh author,
the contract only (`docs/tavla_sync.md`, the tavla section of
`docs/family_services.md`, `docs/tavla.md` §0/§7/§12, the fixed door promises
in `docs/robustness_2026-09-06.md`, the `node` harness), and no line of
`slepau/tavla/src` read while writing. The suite is
`slepau/talebox/tests/it/tavla_blind.rs`, run with `agent test talebox
tavla_blind::`: 21 cells — **20 green, 1 red.**

**Green (20).** Views and send: an unknown well-formed id answers the empty
transcript; a retried POST cannot make two conversations; the user message is
saved before the box replies; a second send while a turn runs is 409; the view
is `seq`/`messages`/`pending` with `pending` message-shaped; the finishing
save leaves `pending` null and no `node` twice; `thinking` rides `pending` and
lands in the saved message and the file; a plain client still gets SSE on the
POST itself; `stop` saves the partial and frees the conversation; a
reconnect's first refetch is the whole truth. Pings and the fold: a durable
change and a rename each ping `conversations` and `conversations/<id>`,
valueless, and bump `seq`; a deleted conversation leaves sidebar and file; the
fold is the truth and the file is its view; a pre-family `.json` is not read.
The house lines: `a_stranger_is_refused_403_at_every_member_door`,
`the_body_cap_holds_over_the_v1_door`, `one_address_cannot_flood_the_door`,
`a_plain_client_hanging_up_mid_answer_leaves_the_next_send_free` (TAVLA-2's
fix, re-won blind).

**Red (1) — `dropping_a_message_takes_it_out_of_the_transcript`: a drop the
box records but does not make.** §2's doors promise `drop` stays, and
`docs/tavla_sync.md`'s ping row lists it among the durable changes that save
and bump `seq`. The cell sends exactly what `web/apps/tavla/store.js`'s
`delete_message` sends; the door answered **200** with a bumped `seq` and the
ask still in the transcript. A scratch probe dropped the leaf and it worked,
so it is the **non-leaf** case — the person's own message with the answer
hanging off it — that is accepted, recorded, and silently not applied.
Judgement: **the code looks wrong**; a red cell is the deliverable. **Fixer's
pass (2026-09-16): confirmed, carried `#[ignore]`d while the semantics waits
on the user** — an explicitly cleared head is spelled the same as an absent
one, so the view falls back to the newest leaf. The call (empty the chat,
delete it, or refuse with a sentence?) is the user's; `docs/tavla.md` §2 gets
its sentence when it is made.

**Observations, ambiguities, gaps (no cell).**

- **The transcript view's fields.** The block shows `{seq, messages,
  pending}`; the box also carries `id`, `title`, `effort`, `effort_used` and
  `head` — the cell asserts presence, not exclusivity, and the doc's block
  could say "at least".
- **`pending`'s node is a placeholder** — a bare 5-letter proquint mid-turn
  against the saved derived key, exactly the drift §9 P1 names; a blind cell
  comparing nodes rather than key sets would red on it.
- **A malformed body reaches the deserializer before the refusal** — a
  logged-out POST with `{}` answers 422, not 403. Noted, not judged a broken
  promise.
- **The retry cell promises one conversation, not one message** —
  client-minted message ids are P8's, deferred by name.
- **Not reachable from this harness, named:** the four device rules (the web
  store's — `web/apps/tavla/sync.test.js` covers them); two-box cells (need a
  joined pair and a way to read facts); the idle/reaper timeouts; a dropped
  ping (no seam).

## The cold grid's held connections (2026-09-21)

**Asked.** A dense grid asks one `GET /kurji/blob/{blake3}/thumb?max=125` per
cell (`web/apps/kurji/attic.js`, `THUMB_SMALL`), the browser gives six
connections per origin, and `attic::thumb` awaited the whole derive on a
`VersionPath::Queue` — unlike `media_get`, which answers `202 + Retry-After`
past `LONG_BUILD_SECS`. Measured on the dev box: 605
`max=125_2&type=image/webp` builds in ~3 min, median 1.0 s, max 41 s — a
100–200-cell window is 30–60 s of blank cells, and a cell already scrolled
away still held its connection. An `<img>` that gets any non-200 bakes itself
into the session's `no_thumb` set, so a bare `202` would have been a
regression.

**Found.** (1) The planner's predictor can never fire for a rung of this door:
`plan::build_eta` answers `STILL_SECS` for every key `thumb_version` can mint,
and the 41 s max is *queue wait*, which `build_eta` does not see — the escape
had to be a policy per ask. (2) Two spellings of the wait already existed
(`media_get` queued the caller's oneshot directly; `attic::thumb` sent over
the conversion service's mpsc) — the "one spelling" the fix owed.

**Fix decision.** `slepau/kurji/src/db/wait.rs`'s `build_or_come_back(db,
task_tx, _ref, wait)` owns the eta, the patience decision, the queueing, the
caller's oneshot and the error mapping (`Unbuilt::{NoService, Deleted,
Failed}`); `media_get` reaches it with `Wait::Viewer` (unchanged) and
`attic::thumb` gained it. The thumb door's policy is per ask: an ask below the
door's default (`max` < `THUMB_MAX`) gets `Wait::Cell`, which never holds. The
client probes on the `<img>`'s `error`: a `204` is final; a `202` sleeps the
door's `Retry-After`, doubled and capped at 20 s, up to `THUMB_PROBES = 8`,
then shows the glyph *for now*, never baked; the warm path is untouched (no
probe per cell). Tests, red first:
`a_cold_grid_ask_comes_back_instead_of_holding` red on the unpatched tree,
green with the fix; `a_failed_build_still_ends_as_no_thumb`;
`web/apps/kurji/attic.test.js` pins the probe's four verdicts and the
backoff's floor and cap.

**Measured, structurally.** Every first ask is answered on the spot under the
fix — 0 of 300 held against 300 of 300 before — and a first ask costs ~1 ms
instead of ~2 s (harness `attic::tests::the_cold_grid_asks_six_ways`,
`#[ignore]`d, 300 real PNGs, none derived). The wall-clock columns are the
shared box's, so the numbers to trust are the ask and the connection; the fix
changes who waits, not build throughput.

**Carried.**

- **The client's probe is bounded but not visibility-aware** — the socket's
  `media/{id}` broadcast is the honest replacement, and its own seam (the
  attic rows are keyed by hash, the counter's by id).
- **`Retry-After` is the planner's per-build eta, not queue-aware** — the
  client's own backoff covers the real wait on a busy box.
- **`attic.rs` is past 2,300 lines**, ~300 of them this harness (test-only);
  the next touch should split the doors' tests out. `cargo clippy -p kurji` is
  not warning-free on this nightly (pre-existing); this change adds none.

## The grid loads honestly: placeholders, right-size asks, a bounded flow (2026-09-23)

**Asked.** Scrolling a long view (1,085 tiles) is very slow, and tiles first
appear as a wall of the browser's torn-image glyph with the truncated `alt`
name, or an empty dark box in the widest cells. The mechanism: the browse cell
was a bare `<img>` with **no `max`**, and the wait policy (2026-09-21) read
the *rung* as the ask's class, so a browse cell took the viewer's hold;
nothing pre-warmed the rung, so every tile's first look was a cold derive at
the box's ~3.1–3.7 builds/s. The door's own `max=125_2` and the facts door's
pre-warm (`attic::prewarm_thumbs`) joined the same day — the rule below is
about the *wait*: a cold ask still comes back instead of holding. And the
flow's `shown_count` grew by 240 at the scroller's bottom, so a full scroll
ended with all 1,085 cells and their observers in the DOM.

**Fixed — four rules, one per face of the defect.**

1. **The ask's class, not its rung, is the wait's own business**
   (`slepau/kurji/src/db/wait.rs`). `attic::thumb` is a *grid's* door: its
   cold answer is `Wait::Cell` at every rung including the door's own 500
   default. The viewer's holds stay at `media_get`, where a grid rung (the
   gallery's `500_2` and below, `POSTER_Q`) queues and a look above it (the
   default's `2000_2`, a stage's `1000_2`) holds. *A grid cell never holds a
   connection; the viewer door is the only place a person waits on a build.*
2. **A cell asks the rung its box lands on** (`attic.js`'s
   `thumb_need`/`thumb_max`): the cell's own measured area at the screen's
   density, snapped **down** the planner's ladder and capped at `THUMB_MAX` —
   a 170px phone row asks `250`, a 270px desktop row `500`, the field's
   34–46px cells `125`. The measurements behind "smallest honest rung" (a cold
   `500_2` of a 4032×3024 JPEG: 4.58 s before the dev-profile decode fix, 1.14
   s after, the decode dominating) say a smaller rung buys the resample, not
   the decode.
3. **The browser never paints a state** (`web/apps/kurji/Thumb.svelte`).
   `thumb_probe` (pure, `attic.js`) fetches, reads the status, and only a
   `200` becomes an `<img>` — from an object URL, `alt=""` — so no torn glyph
   and no `alt`-as-message can paint; `202`/`204`/`404`/refusal each render as
   the cell's own glyph, sweep, or tone, honouring `Retry-After` (bounded by
   `THUMB_PROBES = 45` and a 90 s clock, never spinning). The field's dense
   cells keep their `<img>` and drop the `alt`; the counter wing follows the
   same rule through `Media.svelte`; one `Map` per room holds the states, so a
   state change is a class toggle.
4. **The browse flow stops growing without bound** (`lens.js`'s `flow_step`,
   pure; `Room.svelte`'s `recycle_flow`): rows leaving the top collapse into a
   size-neutral `padding-top` (exactly their measured height) and are mounted
   again, newest block first, so a tile that stays mounted never moves and the
   scrollbar stops growing past a window; the observers, decodes and DOM go
   with the cells.

**Measured, structurally.** Node (`lens.test.js`'s 1,085-tile simulation): the
mounted set peaks at **306 cells** against 1,085 unwindowed, and 10× the
corpus still mounts ~306; tile 600's own y is asserted unchanged at every
step. Rust, red first: `ends::a_grid_rung_ask_queues_where_a_stage_look_holds`
(the `500_2` ask `202`s in ~1 ms where the unpatched tree held and answered
`200`; the `2000_2` stage ask still holds) and
`attic::a_grid_ask_at_the_galleries_rung_queues_too`. DOM: 0 added nodes per
cell. Not measured: frame-time in a real browser (the brief forbids booting
one).

**What a person sees.** Tiles, not holes: each cell shows the kind's glyph,
the cold ones wear a slow band of light, and as the queue drains the picture
fades in one tile at a time in queue order; a `204` keeps the glyph, a `404`
darkens, a refusal dims and a fresh look asks again. The scrollbar stops
growing past a window: 1,085 tiles, ~306 mounted, no jumps, no re-asks of a
settled tile.

**The known flake: verdict.**
`attic::tests::a_cold_grid_ask_comes_back_instead_of_holding` was the *test*,
not the door: it re-asked every 25 ms against a full suite's load. It now
re-asks on the door's own `Retry-After` with a 60 s wall clock and lets the
queue drain; the seam's contract is unchanged.

**Two cells that read the old hold.**
`attic::tests::a_kept_thumb_derives_on_demand_and_caches` and
`the_grids_look_is_its_own_far_lighter_rung` now come back on the door's own
`Retry-After`, sharing a `drained` helper; their subjects are unchanged.

**Carried.** No warmer, by the owner's ruling — import CPU is never spent
pre-building rungs; the wait is honest and non-blocking, never shorter. The
client's probe is still not visibility-aware (the socket's `media/{id}`
broadcast is its own seam). The media door's grid line is a rung, not a flag.
The browse window's scene reset re-mounts (size-neutral, invisible).
`attic.rs` is past 2,400 lines.

**Gates.** `node --test "common/**/*.test.js" "apps/**/*.test.js"
lint_islands.test.js` — 1,262 tests (baseline 1,248 + 14 new), 0 fail; `cargo
fmt --all --check`; `agent test kurji`; `agent guards`; `agent atlas check`.

## The load-flaky tail (2026-09-25)

`docs/timeline.md` §2 names the tail; the 2026-09-25 runs on `0be192d3` added
two cells, each green alone and red only beside the suite:

- `slepau/talebox/tests/it/lanli.rs::the_attic_reads_organized_without_a_byte_fetched`
  — red at its own 120 s settle (`SETTLE`) under the suite's load, green
  alone; #269's measurement.
- `slepau/samn/src/socket.rs::socket::tests::views_nodes_single` — the cell
  seeds one limb for node 16 through the test-log DB and reads the node view
  straight back. `node_previews`'s dropoff measured a record's age to `now`,
  so a lone record *was* its own window (`x = 1`, "the oldest") and went with
  98.98 % luck once the read landed in the next wall-clock second — the view
  answered `null`, "unknown node", for a node the log holds. **Fixed
  (2026-10-04):** the dropoff now samples by the window the records
  themselves span, so the newest record of a selection is never dropped.
  `socket::tests::a_lone_record_an_hour_old_is_still_a_preview` pins it, and
  the cell is 600/600 green under the loop that took 7 of 600 red — #289's
  and #287's runs.

Measured red under load and green alone, and the samn cell's cause is fixed
above; the talebox one is not classified further.

