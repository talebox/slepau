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
| `family_directory.md` | record | the directory's surface: `GET`/`PUT /f/<key>`, listing and the publisher, reach cards, address-less invites, relays, multi-family. W1–W8 built 2026-09-11/12; the full `test fed` run went green 2026-09-22 — 62 checks. |
| `family_client.md` | record | the client core and the app: key-first boot, the record cache, dialing and failover, sessions. F0–F7 built; owed: the install proof, G5's `--bundled` lane. |
| `family_services.md` | record | one section per service: its fact vocabulary, merge rule, what materializes, what a first boot rebuilds, what retires. Waves 1–4 built; owed: the disk-pressure trim, zarci's door and migration, samn's `Intake`, vreji's registration. |
| `family_implementation.md` | report | waves 0–3, file by file — kept as the record of a closed set (`timeline.md` §5's one exception). |
| `talebox_plan.md` | record | the 18 promises in prose — `promises.toml` is the enforced copy, and the promise paragraphs are parsed. Chapters 1–3 built. |
| `talebox_implementation.md` | record | what the code converged to: one journal, one pen, one `apply`, the transport rule. The mechanisms are live; "one pen per name" is superseded by `replication.md`. |
| `talebox_recovery.md` | record | the recovery kit and the escrow ceremony — what to do once, yearly, and on the worst day. |
| `talebox_release.md` | record | the release lane: how a box ships, installs and sheds a binary. |

## Services and their designs

| doc | kind | what it is, where it stands |
|---|---|---|
| `anchor.md` | report | the storage doctrine, kurji's tiers, the registry, the spine's shape — kept as the record of why. M0a–M7 built; its two parked ends (the replication story, attic replication) landed 2026-09-11/12, with the disk-pressure trim still owed (`fold_over` landed 2026-09-22). |
| `kurji.md` | record | the caretaker: the four-door mount, views, the honesty rule, churn and watch discipline. §Hardening (folded here 2026-09-21 from `kurji_hardening.md`) carries the 2026-09-09 audit's incident, numbers and id ledger, plus the 2026-09-21 cold-grid amendment. |
| `kurji_planner.md` | record | the media conversion planner: probe → plan → execute, transforms, extractors, the serving edge. Phases 1–6 implemented, with the text/pdf converter since. |
| `lanli.md` | record | the librarian: the floor, groups, evidence, judgment, the budgets — plus §The bench (open), which absorbed the builder bench's Track C (ids 4.4–4.9). |
| `smuni.md` | record | derivable meaning, portable: the floor rules, the near-dup ladder, vectors, the embedded model. Seams 1–4 built 2026-09-09; seam 5 (search's semantic rank) deliberately parked. |
| `dacru.md` | record | the filesystem door: the mount, grace names, the four doors, `ingest`/`adopt`/`watch`, §History. M0–M4 built; speaks note v2 (2026-09-16); the facet room is retired, its verbs shipped as kurji's view fence. |
| `ingest_status.md` | plan | the live ingest card: one notification per run — a two-lane files/bytes bar with landed-of-total (owner's ruling 2026-09-23) — from the box's own run view to dacru's receipt. Built: phase 1 (the card + the run view + the plan riding `X-Batch`), the end state and the watcher's rolling receipt (2026-09-23), the cost wave (2026-09-26); §7's live-box checks and the open questions are what remain. |
| `notes.md` | record | the note: its shape, its `id:` claim and its field clients. Format v2 is built (2026-09-16). |
| `tavla.md` | plan | the house's chat: rooms, membership, the box as a member, `Seen`. Decided 2026-09-16; P1–P9 built 2026-09-16–17, and §12 owns what is honestly left. |
| `tavla_sync.md` | contract | how a conversation reaches every device — one truth, dumb devices. Tests are written against it. |
| `persistence.md` | record | the persistence laws, checkpoints, trim, retention, the `talebox spine` door. Built 2026-09-07; nine services carry a spine (vreji's is built but unregistered). |
| `notifications.md` | record | the ping across the edge: the projection contract, the node and client halves. Built; the Android/iOS device passes are owed. |
| `auth_super.md` | record | super has the box, admin runs the people — the standings, the doors, the settings. Parts 1–2 executed (swept 2026-09-26 at c79826f0). |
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
| `promises.toml` | contract | the 18 promises, each mapped to the tests that keep it. Read by `slepau/talebox/tests/it/promises.rs`; path and format frozen. All 283 `covers` entries resolve — 282 tests and one `code:` cover (promise 17's `common/src/node.rs::close_sessions`), which the reader tells apart by that prefix. |
| `ram.md` | ledger | the measured diagnosis and the budget at scale; its named open items (N1, `fence_writes`) are still open. |
| `net_testing.md` | record | network weather: the vocabulary and the two instruments. Built (swept 2026-09-12). |
| `app_testing.md` | plan | the app end to end: lanes 1–2 green, lane 3 (real pixels) still a plan. |
| `offline.md` | record | the device as a replica: the stance, the per-verb table, the honesty state. Built; per-family since F5 (2026-09-11). |
| `room.md` | record | the kurji island's contract: the IA, the snapshot doors, the engine, the rail. Built (swept 2026-09-26); the builder bench's §1–§2 live here. |
| `robustness_2026-09-06.md` | report | the whole-stack review; §3 trimmed to ids + verdicts (2026-09-21), §5's ratified decisions stand. |
| `dedup_2026-08-30.md` | report | the dedup fix plan; executed 2026-08-31, kept because its item ids are cited as provenance. |
| `voice_audit_2026-09-12.md` | ledger | the voice audit: 22 violations, 15 fixed, seven named sentences still owed (G8). |
| `lanli_smuni_hardening.md` | ledger | the lanli × smuni hardening, built 2026-09-10 — swept 2026-09-26 at c79826f0: the compaction's crash window is closed, N1 narrows to the day-validity seam, and N3 (the chain-id namespace) is the one still unfixed. |
| `readme.md` | — | this file: the map — every doc, its kind and its status, swept 2026-09-26. |

## The surface — `docs/ui/`

| doc | kind | what it is, where it stands |
|---|---|---|
| `ui/plan.md` | ui | the system: one machine, many islands, the per-app index. Built; step 8's 307-following phase dissolved with C4. |
| `ui/auth.md` | ui | the front desk: the access matrix, the desk, the ceremonies. Built, steps 1–7. |
| `ui/chrome.md` | ui | the serration, the visiting gear, the machine's poses. Mostly built (2026-09-07). |
| `ui/federation.md` | ui | the map and the morph. Built; the map rides the tour (not the solo state), the guest-door still has no page mounting it, and the `app stack --bundled` webview validation is owed. |
| `ui/interiors.md` | ui | what each island is like inside. Partly built. |
| `ui/audit_views.md` | report | kurji's room — the Library and the dacru seam: a read-only audit, ranked defects K1–K10, each with the fix's shape. Read before touching the room; the fixes are owed. |
| `ui/vreji.md` | ui | the caretaker's room: the recording rulebook and the readers. Built. |
| `ui/audit_shell.md` | report | the shell audited 2026-09-21: the frame, the door, the cross-island trip, the promises' user-visible faces — SHELL-1–12 ranked, the top five drilled to brief depth. |
| `ui/audit_librarian.md` | report | the librarian audit (2026-09-21): the kurji × lanli seam — the filing line's trigger, two counts of one population, "Places" as labels, told vs derived. |
| `ui/audit_kurji.md` | report | the kurji read side audited 2026-09-21 (grid, walk, lightbox, other rooms, the states a real box produces): 17 ranked findings, the top five drilled. K1 (a failed read rendered as a deletion), K2 (the wordless spinner), K3 (stale search text) and K4 (the shelf's impossible poster) fixed 2026-09-22 — `docs/room.md` §2/§6/§7, `docs/kurji.md` §Hardening; K5–K17 are owed. |
| `ui/audit_apps.md` | report | the non-kurji surfaces, audited 2026-09-21 at `87cf49bb`: chunk's note editor throws on open, tavla's ✕ has no guard, zarci's checkout is fiction; vreji is sound. |
| `ui/audit_rendering.md` | report | the rendering audit (2026-09-22): the type/spacing/glyph/overflow grammar, counted — scales, clipping rows, breakpoint collisions, a ranked defect list. Docs only; the shared-scale decision is the owner's. |
| `ui/audit_feel.md` | report | the room's feel, measured 2026-09-22 at 12 and 449 records with real chromium: a boot asks the picture door ~142 times, the cut's worst frame gap is 60–113 ms, the settle is a 300 ms debounce on a 10–20 ms ask — and the words strip's grammar (a mode greyed like a disabled one, an `and…` placeholder read as a clipped chip, hints the ellipsis eats). FEEL-1–12 ranked, the top five drilled, the method and commands included. |
| `ui/audit_chunk.md` | report | chunk's editor audited 2026-09-23, at `d4788ddc`: a create's seed counts as typing, so the field editor never takes the box's answer (the empty chunk — and one keystroke from replacing the note's body); `bind:fields` binds nothing, so the preview pane never moves; the raw textarea's `id:` line is the note's own block; the field editor's body writes its own value on every keystroke. CH-1–CH-6 ranked, three red pins (an SSR render, a `bind:` scan, a lane-2 import), and §6 clears `beba0b6d`'s store→component import: no cycle, but `test app` can't load chunk's store. |
| `ui/audit_noise.md` | report | text doing a visual's job, audited 2026-09-25 at `bec7f143`: the vocabulary's **Show, don't tell.**, its worked example (a grid cell's own placeholder), and the worst offenders anchored and ranked by what a person meets. All twelve rows were fixed on 2026-09-26 by the grid and noise waves; the doc keeps the audit's method and its load-bearing list. |
| `ui/atlas.md` | — | **generated** by `atlas render`; never hand-edit. |

## Stories

`docs/tales/` are the writers' corpus — the first boot's read-aloud among
them — with their own process. Where a tale covers a user-facing string,
the tale wins and the code follows it. Leave them alone.

## Folded and deleted (2026-09-16 and 2026-09-21)

Seven docs whose work had landed, folded into their owners and removed.
They are recoverable from git history, and named here so an old citation
is not a dead end:

| gone | folded into |
|---|---|
| `family_cutover.md` | `docs/replication.md` (the fact envelope, the one-transaction adoption, the strip list), `docs/persistence.md` (the trim's law), `docs/testing.md` (the owed `test fed` legs) |
| `talebox_federation.md` | `docs/family.md` (the wire, the join's tiers, key delivery, lasna's TLS), `docs/replication.md` (the pool's claim/heal caveat), `docs/talebox_release.md` (the release wave) |
| `talebox_family.md` | `docs/talebox_recovery.md` (custody), `docs/talebox_release.md` (the release lane and the one-binary front door), `docs/offline.md`; its two open questions are `docs/timeline.md` §2's |
| `kurji_hardening.md` | `docs/kurji.md` §Hardening (the incident, the numbers, the ledger I1/D1–D8/R1–R9/P1–P17/S1–S9, the owed smoke) |
| `builder_bench_2026-09-09.md` | `docs/lanli.md` §The bench (open) (ids 4.4–4.9); §1–§2 were already in `docs/room.md` |
| `code_review_2026-09-12.md` | `docs/timeline.md` §2 (the reviews bullet — F5, F6, Q10's oversized files) |
| `code_review_2026-09-12b.md` | `docs/timeline.md` §2 (the reviews bullet — all its findings fixed; F5/F6 and Q10's residual named) |
