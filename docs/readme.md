# The docs — the map

One line per document: what it is and where it stands. Read this first,
then the doc that owns your question. **Where a plan and a record
disagree, the record wins; where two plans disagree, the newer one wins
and says so on its face.**

Kinds used below:

- **record** — the design of record for its area. Read this one.
- **contract** — machine-read or test-enforced; the path and format are frozen.
- **plan** — not built, or partly built; it owns the remaining work.
- **ledger** — a dated record with open items someone still owes.
- **report** — a dated audit, kept where its finding ids are still cited.
- **ui** — the surface; see `docs/ui/`.

## The family data plane

| doc | kind | what it is, where it stands |
|---|---|---|
| `family.md` | record | one key, one record, any box — the family's identity, discovery and policy. Built in waves (C0–C4, W1–W8, F0–F7), 2026-09-10 → 12; `timeline.md` §2 names what remains. |
| `replication.md` | record | the engine behind the record: facts by union, seals with marks, blobs by placement, the fold. Built 2026-09-11/12 and matrix-proven. |
| `doc_format.toml` | record | the record itself, field by field — the spec `family.md` cites. |
| `family_directory.md` | plan | `GET/PUT /f/<key>`, listing, reach cards, the invite fold, relays. W1–W8 built 2026-09-11/12; the 2026-09-12 `test fed` run stopped by hand, so its move/restore legs are owed a full run. |
| `family_client.md` | plan | the client core and the app: key-first boot, the record cache, dialing and failover, sessions. F0–F7 built; what remains is the install proof, G5's `--bundled` lane. |
| `family_cutover.md` | plan | the strip list, the fact envelope, the live receiver, the one-writer mailbox — and C4's deletions landed 2026-09-12. C0–C4 built; the full `test fed` run is owed. |
| `family_services.md` | plan | one section per service: fact vocabulary, merge rule, materialization, retirements. Waves 1–4 built; kurji's bytes half is S0–S3, its `fold_over` and disk-pressure trim owed. |
| `family_implementation.md` | report | waves 0–3, file by file — kept as the record of a closed set (`timeline.md` §5's one exception). |
| `talebox_federation.md` | plan | the wire's messages, pool multi-node (spread/heal/join/wave), the join ceremony. The ownership/routing half is superseded by `family.md`; C4 deleted its homing half. |
| `talebox_family.md` | report | chapter 2: pool v1, the escrow and the kit, the exit hatch, releases, the public tier — kept as the record of the design. The kit, release lane and filesystem door now have live docs of their own. |
| `talebox_plan.md` | record | the 18 promises in prose — `promises.toml` is the enforced copy, and the promise paragraphs are parsed. Chapters 1–3 built. |
| `talebox_implementation.md` | record | what the code converged to: one journal, one pen, one `apply`, the transport rule. The mechanisms are live; "one pen per name" is superseded by `replication.md`. |
| `talebox_recovery.md` | record | the recovery kit and the escrow ceremony — what to do once, yearly, and on the worst day. |
| `talebox_release.md` | record | the release lane: how a box ships, installs and sheds a binary. |

## Services and their designs

| doc | kind | what it is, where it stands |
|---|---|---|
| `anchor.md` | report | the storage doctrine, kurji's tiers, the registry, the spine's shape — kept as the record of why. M0a–M7 built; its two parked ends (the replication story, attic replication) landed 2026-09-11/12, with `fold_over` and the trim still owed. |
| `kurji.md` | record | the caretaker: the four-door mount, views, the honesty rule, churn and watch discipline. §Hardening (folded here 2026-09-21 from `kurji_hardening.md`) carries the 2026-09-09 audit's incident, numbers and id ledger, plus the 2026-09-21 cold-grid amendment. |
| `kurji_planner.md` | record | the media conversion planner: probe → plan → execute, transforms, extractors, the serving edge. Phases 1–6 implemented, with the text/pdf converter since. |
| `lanli.md` | record | the librarian: the floor, groups, evidence, judgment, the budgets — plus §The bench (open), which absorbed the builder bench's Track C (ids 4.4–4.9). |
| `smuni.md` | record | derivable meaning, portable: the floor rules, the near-dup ladder, vectors, the embedded model. Seams 1–4 built 2026-09-09; seam 5 (search's semantic rank) deliberately parked. |
| `dacru.md` | record | the filesystem door: the mount, grace names, the four doors, `ingest`/`adopt`/`watch`, §History. M0–M4 built; speaks note v2 (2026-09-16); the facet room is retired, its verbs shipped as kurji's view fence. |
| `notes.md` | record | the note: its shape, its `id:` claim and its field clients. Format v2 is built (2026-09-16). |
| `tavla.md` | plan | the house's chat: rooms, membership, the box as a member, `Seen`. Decided 2026-09-16; P1–P9 built 2026-09-16–17, and §12 owns what is honestly left. |
| `tavla_sync.md` | contract | how a conversation reaches every device — one truth, dumb devices. Tests are written against it. |
| `persistence.md` | record | the persistence laws, checkpoints, trim, retention, the `talebox spine` door. Built 2026-09-07; eight services carry a spine. |
| `notifications.md` | record | the ping across the edge: the projection contract, the node and client halves. Built; the Android/iOS device passes are owed. |
| `auth_super.md` | record | super has the box, admin runs the people — the standings, the doors, the settings. Parts 1–2 executed (swept 2026-09-21). |
| `auth_roles.md` | report | the founding fold: sites away, roles in, the terminal's first super. Executed 2026-08-28. |
| `faces.md` | plan | people in the library: naming, clusters, forget-a-face. Nothing built; after the camping trip. |
| `sorcu.md` | plan | the household stock: `Ledger<D>`, record reality, gate promises. Nothing built; after the camping trip. |

## Process, testing, and the ledgers

| doc | kind | what it is, where it stands |
|---|---|---|
| `timeline.md` | record | the goal map: what "done" means, the camping trip, G1–G9, the order, §2's where-we-stand (2026-09-21). |
| `best_practices.md` | record | how the work is done: the gates, errors, state, sizes, tests, reviews. In force now. |
| `testing.md` | contract | the layers, the commands, the runner conventions, and each lane's status. |
| `matrix.md` | contract | the matrix — floor A (live), floor B (planned), floor C (`#[ignore]`d soak) — and the blind-hunt record. |
| `promises.toml` | contract | the 18 promises, each mapped to the tests that keep it. Read by `slepau/talebox/tests/it/promises.rs`; path and format frozen. All 282 `covers` entries resolve — one soundness gap, promise 17's cover is a name not a test. |
| `ram.md` | ledger | the measured diagnosis and the budget at scale; its named open items (N1, `fence_writes`) are still open. |
| `net_testing.md` | record | network weather: the vocabulary and the two instruments. Built (swept 2026-09-12). |
| `app_testing.md` | plan | the app end to end: lanes 1–2 green, lane 3 (real pixels) still a plan. |
| `offline.md` | record | the device as a replica: the stance, the per-verb table, the honesty state. Built; per-family since F5 (2026-09-11). |
| `room.md` | record | the kurji island's contract: the IA, the snapshot doors, the engine, the rail. Built (swept 2026-09-11); the builder bench's §1–§2 live here. |
| `robustness_2026-09-06.md` | report | the whole-stack review; §3 trimmed to ids + verdicts (2026-09-21), §5's ratified decisions stand. |
| `dedup_2026-08-30.md` | report | the dedup fix plan; executed 2026-08-31, kept because its item ids are cited as provenance. |
| `voice_audit_2026-09-12.md` | ledger | the voice audit: 22 violations, 15 fixed, seven named sentences still owed (G8). |
| `lanli_smuni_hardening.md` | ledger | the lanli × smuni hardening, built 2026-09-10 — with N3, the compaction crash window still unfixed and N1 still open. |
| `readme.md` | — | this file: the map — every doc, its kind and its status, swept 2026-09-21. |

## The surface — `docs/ui/`

| doc | kind | what it is, where it stands |
|---|---|---|
| `ui/plan.md` | ui | the system: one machine, many islands, the per-app index. Built; step 8's 307-following phase dissolved with C4. |
| `ui/auth.md` | ui | the front desk: the access matrix, the desk, the ceremonies. Built, steps 1–7. |
| `ui/chrome.md` | ui | the serration, the visiting gear, the machine's poses. Mostly built (2026-09-07). |
| `ui/federation.md` | ui | the map and the morph. Built; the map rides the tour (not the solo state), the guest-door still has no page mounting it, and the `app stack --bundled` webview validation is owed. |
| `ui/interiors.md` | ui | what each island is like inside. Partly built. |
| `ui/vreji.md` | ui | the caretaker's room: the recording rulebook and the readers. Built. |
| `ui/atlas.md` | — | **generated** by `atlas render`; never hand-edit. |

## Stories

`docs/tales/` are the writers' corpus — the first boot's read-aloud among
them — with their own process. Where a tale covers a user-facing string,
the tale wins and the code follows it. Leave them alone.

## Folded and deleted (2026-09-16 sweep, landed 2026-09-21)

Four docs whose work had landed, folded into their owners and removed.
They are recoverable from git history, and named here so an old citation
is not a dead end:

| gone | folded into |
|---|---|
| `kurji_hardening.md` | `docs/kurji.md` §Hardening (the incident, the numbers, the ledger I1/D1–D8/R1–R9/P1–P17/S1–S9, the owed smoke) |
| `builder_bench_2026-09-09.md` | `docs/lanli.md` §The bench (open) (ids 4.4–4.9); §1–§2 were already in `docs/room.md` |
| `code_review_2026-09-12.md` | `docs/timeline.md` §2 (the reviews bullet — F5, F6, Q10's oversized files) |
| `code_review_2026-09-12b.md` | `docs/timeline.md` §2 (the reviews bullet — all its findings fixed; F5/F6 and Q10's residual named) |
