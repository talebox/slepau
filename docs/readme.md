# The docs — the map

One line per document: what it is and where it stands. Read this first,
then the doc that owns your question. **Where a plan and a record
disagree, the record wins; where two plans disagree, the newer one wins
and says so on its face.** The docs are kept small on purpose
(`docs/best_practices.md` §9): one owner per fact, a witness rather than
a line number, and **delete, don't archive** — a superseded doc goes in
the commit that supersedes it, and git history is the archive.

Kinds used below:

- **record** — the design of record for its area. Read this one.
- **contract** — machine-read or test-enforced; the path and format are frozen.
- **plan** — not built, or partly built; it owns the remaining work.
- **ledger** — a dated record with open items someone still owes.
- **ui** — the surface; see `docs/ui/`.
- **generated** — a tool writes it; never hand-edit.

## The family data plane

| doc | kind | what it is, where it stands |
|---|---|---|
| `docs/family.md` | record | one key, one record, any box — the family's identity, discovery and policy. Where two docs disagree about who owns what, this one wins. |
| `docs/replication.md` | record | the engine behind the record: facts by union, seals with marks, blobs by placement, the fold. |
| `docs/doc_format.toml` | record | the record itself, field by field — the spec `family.md` cites and the `talebox doc` tool writes against. |
| `docs/family_directory.md` | record | the directory's surface: `GET`/`PUT /f/<key>`, listing and the publisher, reach cards, address-less invites, relays, multi-family. |
| `docs/family_client.md` | record | the client core and the app: key-first boot, the record cache, dialing and failover, sessions. Owed: the install proof, G5's `--bundled` lane. |
| `docs/family_services.md` | record | one section per service: its fact vocabulary, merge rule, what materializes, what a first boot rebuilds, what retires. |
| `docs/family_implementation.md` | record | waves 0–3, file by file — the closed set's record (`best_practices.md` §9's one intentional exception). |
| `docs/talebox_plan.md` | record | the 18 promises in prose, with the five failure walkthroughs. `promises.toml` is the enforced copy, and `promises.rs` parses this file's two numbered lists. |
| `docs/talebox_implementation.md` | record | what the code converged to: one journal, one pen, one `apply`, the transport rule. |
| `docs/talebox_recovery.md` | record | the recovery kit and the escrow ceremony — what to do once, yearly, and on the worst day. |
| `docs/talebox_release.md` | record | the release lane: how a box ships, installs and sheds a binary. |

## Services and their designs

| doc | kind | what it is, where it stands |
|---|---|---|
| `docs/anchor.md` | record | the storage doctrine, kurji's tiers, the reference registry, the spine's shape. |
| `docs/kurji.md` | record | the caretaker: the four-door mount, views, the honesty rule, churn and watch discipline. §Hardening carries the 2026-09-09 audit's id ledger. |
| `docs/kurji_planner.md` | record | the media conversion planner: probe → plan → execute, transforms, extractors, the serving edge. |
| `docs/lanli.md` | record | the librarian: the floor, groups, evidence, judgment, the budgets — plus §The bench (open). |
| `docs/smuni.md` | record | derivable meaning, portable: the floor rules, the near-dup ladder, vectors, the embedded model. Seam 5 (search's semantic rank) is deliberately parked. |
| `docs/dacru.md` | record | the filesystem door: the mount, grace names, the four doors, `ingest`/`adopt`/`watch`. |
| `docs/ingest_status.md` | plan | the live ingest card — one notification per run, the run view, the watcher's rolling receipt. §7's live-box checks and open questions are what remain. |
| `docs/notes.md` | record | the note: its shape, its `id:` claim and its field clients. Format v2 is built. |
| `docs/tavla.md` | record | the house's chat: rooms, membership, the box as a member, `Seen`. §12 keeps what is honestly left. |
| `docs/tavla_sync.md` | contract | how a conversation reaches every device — one truth, dumb devices. Tests are written against it. |
| `docs/persistence.md` | record | the persistence laws, checkpoints, trim, retention, the `talebox spine` door. |
| `docs/notifications.md` | record | the ping across the edge: the projection contract, the node and client halves. The phone device passes are the named absence. |
| `docs/auth_super.md` | record | super has the box, admin runs the people — the standings, the doors, the settings. |
| `docs/auth_roles.md` | record | the founding fold's five decisions and the standings table (auth's code cites Decisions 1–5). |
| `docs/faces.md` | plan | people in the library: naming, clusters, forget-a-face. Nothing built; naming is pull-only. |

## Process, testing, and the ledgers

| doc | kind | what it is, where it stands |
|---|---|---|
| `docs/timeline.md` | record | the goal map: what "done" means, the camping trip, G1–G9, the order, §2's where-we-stand and §6's named after-work. |
| `docs/best_practices.md` | record | how the work is done: the gates, errors, state, sizes, tests, reviews. In force now. |
| `docs/testing.md` | contract | the layers, the commands, the runner conventions, and each lane's status. |
| `docs/matrix.md` | contract | the matrix — floor A (live), floor B (planned), floor C (`#[ignore]`d soak) — and the blind-hunt record. |
| `docs/promises.toml` | contract | the 18 promises, each mapped to the tests that keep it. Read by `slepau/talebox/tests/it/promises.rs`; path and format frozen. |
| `docs/ram.md` | ledger | the byte rules, the RAM budget at scale, and the open items (N1, `fence_writes`). |
| `docs/net_testing.md` | record | network weather: the vocabulary and the two instruments. |
| `docs/app_testing.md` | plan | the app end to end: lanes 1–2 green, lane 3 (real pixels) still a plan. |
| `docs/offline.md` | record | the device as a replica: the stance, the per-verb table, the honesty state. |
| `docs/room.md` | record | the kurji island's contract: the IA, the snapshot doors, the engine, the rail. |
| `docs/robustness_2026-09-06.md` | ledger | the whole-stack review, kept as its finding index: `POOL-*`…`WEB-*` with their rulings, and §5's ratified decisions. |
| `docs/dedup_2026-08-30.md` | ledger | the executed dedup fix plan, kept as its item index (1.1–3.9) because code and scripts cite item numbers. |
| `docs/readme.md` | — | this file: the map — every doc, its kind and its status, swept 2026-10-04. |

## The surface — `docs/ui/` and the room

| doc | kind | what it is, where it stands |
|---|---|---|
| `docs/ui/plan.md` | ui | the system: one machine, many islands, the per-app index, the vocabulary, and **§Owed** — every open UI finding, id by id. |
| `docs/ui/chrome.md` | ui | the serration, the visiting gear, the machine's poses. |
| `docs/ui/auth.md` | ui | the front desk: the access matrix, the desk, the ceremonies. |
| `docs/ui/vreji.md` | ui | the caretaker's room: the recording rulebook and the readers. |
| `docs/ui/atlas.md` | generated | **`atlas render` writes it**; never hand-edit. `agent atlas check` keeps it current. |

## Stories

`docs/tales/` are the writers' corpus — the first boot's read-aloud among
them — with their own process. Where a tale covers a user-facing string,
the tale wins and the code follows it. Leave them alone.

## Folded and deleted

Docs whose work landed, folded into their owners and removed. They are
recoverable from git history, and named here so an old citation is not a
dead end.

**2026-09-26 — the consolidation:**

| gone | folded into |
|---|---|
| `ui/audit_views.md`, `ui/audit_kurji.md`, `ui/audit_shell.md`, `ui/audit_apps.md`, `ui/audit_chunk.md`, `ui/audit_feel.md`, `ui/audit_librarian.md`, `ui/audit_rendering.md` | `docs/ui/plan.md` §Owed (the still-owed ids, one line each) |
| `ui/audit_noise.md` | nothing — all twelve rows were fixed 2026-09-26; its rule is `docs/ui/plan.md` §The vocabulary |
| `ui/federation.md` | `docs/ui/plan.md` §Federation |
| `ui/interiors.md` | `docs/ui/plan.md` §Interiors (§The vocabulary, §Show, don't tell) |
| `voice_audit_2026-09-12.md` | `docs/timeline.md` §2 (the seven still-owed sentences); its rule set is `AGENTS.md` §User-facing strings |
| `sorcu.md` | `docs/timeline.md` §2/§6 (the not-started stock kernel) |
| `lanli_smuni_hardening.md` | `docs/lanli.md` (Ruling 3/S2, N1, N3, P12's numbers), `docs/smuni.md` §What must not move |

**2026-09-21 — the first sweep:**

| gone | folded into |
|---|---|
| `family_cutover.md` | `docs/replication.md` (the fact envelope, the one-transaction adoption, the strip list), `docs/persistence.md` (the trim's law), `docs/testing.md` (the owed `test fed` legs) |
| `talebox_federation.md` | `docs/family.md` (the wire, the join's tiers, key delivery, lasna's TLS), `docs/replication.md` (the pool's claim/heal caveat), `docs/talebox_release.md` (the release wave) |
| `talebox_family.md` | `docs/talebox_recovery.md` (custody), `docs/talebox_release.md` (the release lane and the one-binary front door), `docs/offline.md`; its two open questions are `docs/timeline.md` §2's |
| `kurji_hardening.md` | `docs/kurji.md` §Hardening (the incident, the numbers, the ledger I1/D1–D8/R1–R9/P1–P17/S1–S9, the owed smoke) |
| `builder_bench_2026-09-09.md` | `docs/lanli.md` §The bench (open) (ids 4.4–4.9); §1–§2 were already in `docs/room.md` |
| `code_review_2026-09-12.md` | `docs/timeline.md` §2 (the reviews bullet — F5, F6, Q10's oversized files) |
| `code_review_2026-09-12b.md` | `docs/timeline.md` §2 (the reviews bullet — all its findings fixed; F5/F6 and Q10's residual named) |
