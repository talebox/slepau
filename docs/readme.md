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
| `docs/rilti.md` | plan | the listening, over kurji: play history and playlists as family facts, the pure ranker, and the phone's own download store. Slices 1 (the shelf: `slepau/rilti`, `web/apps/rilti`), 2 (the play log: `POST /rilti/played`, `GET /rilti/history`, the app reporting what it plays), 3 (what's next: `rank`, `POST /rilti/suggest`) and 4 (playlists: `POST /rilti/playlist`, `GET /rilti/playlists`, the LWW fold and the Playlists tab) are built; download is planned. |
| `docs/downloads_and_sharing.md` | plan | **postponed 2026-11-28, decided and studied, nothing built.** Two campaigns that touch one record's two facts: the bytes on a device (three cache classes — general 256 MiB/32 MiB, audio 1 GiB/100 MB, a pinned download unlimited and uncounted; `pins.json` labels over the one store; the album's button in rilti) and who may read a record on the box (the interim household view scope, the three hand-spelled `public` socket refusals, and the intent that supersedes both: **one audience per record**, fed by the public flag/link, a shared note's per-member ACL — and through it tavla's pictures — the household, and a new shared collection of records). §Open questions is what it takes to open it. |
| `docs/vidni.md` | plan | the screen pose: a device that is a screen — the gear on black, the sound's blurred cover and transport, a note, a video, a 2 s fade, driven by a hand over the `stage/{device}` row the box keeps (**not** a push payload: `common::push` carries nothing). Design decided 2026-11-16, slices 1–4 built 2026-11-19; §7.9 is pairing a screen (a code and a hand's signature) and §7.9.1 the discovery that gives a fresh install its address; §5 is the owner's done-list, §6 the proof and the ledger, §8 what is still unverified. |
| `docs/transcription.md` | record | the transcription payload: one listen, the canonical WebVTT with cues, the projections owed off it, and the artifact's home under `cache/derived/`. §What is not built names every remaining piece. |
| `docs/peaks.md` | record | the waveform, as numbers: `@peaks:s1`'s fold (one bucket per quarter second, 200–2000, from the record's own length), the row-as-queue road that draws it and the stale-length check, and the `/{id}/peaks` door (200 / 202 / 404). The drawing surface is the client's. |
| `docs/lanli.md` | record | the library: the ask's contracts, the cap→row resolution, the parsers and refusal names, the judgment keys, the floor, groups, evidence, judgment and told — plus §The bench (open). |
| `docs/smuni.md` | record | derivable meaning, portable: the floor rules, the near-dup ladder, vectors, the embedded model. Seam 5 (search's semantic rank) is deliberately parked. |
| `docs/dacru.md` | record | the filesystem door: the mount, grace names, the four doors, `ingest`/`adopt`/`watch`. |
| `docs/ingest_status.md` | plan | the live ingest card — one notification per run, the run view, the watcher's rolling receipt. §7's live-box checks and open questions are what remain. |
| `docs/notes.md` | record | the note: its shape, its `id:` claim and its field clients. Format v2 is built. |
| `docs/tavla.md` | record | the house's chat: rooms, membership, the box as a member, `Seen`. §12 keeps what is honestly left. |
| `docs/tavla_sync.md` | contract | how a conversation reaches every device — one truth, dumb devices. Tests are written against it. |
| `docs/persistence.md` | record | the persistence laws, checkpoints, trim, retention, the `talebox spine` door. |
| `docs/notifications.md` | record | the ping across the edge: the projection contract, the node and client halves. The phone device passes are the named absence. |
| `docs/auth_super.md` | record | super has the box, admin runs the people — the standings, the doors, the settings. |
| `docs/auth_refresh.md` | plan | what a *renewed* session may carry, and the open question about standing surviving a renewal — the research, not a decision. |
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
| `docs/readme.md` | — | this file: the map — every doc, its kind and its status, swept 2026-10-10. |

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

**2026-10-10 — the librarian becomes a library:**

| gone | folded into |
|---|---|
| `lanli_plan.md` | `docs/lanli.md` (the library's record), `docs/kurji.md` (the store, the read half and the loop), `docs/smuni.md` and `docs/family_services.md` (their stances), `docs/ui/plan.md` (no mind bound), `docs/transcription.md` (the payload: one listen, the canonical VTT and its projections) |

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

**2026-09-16 — the tales review pass:**

| gone | folded into |
|---|---|
| `tales/luka.md`, `tales/remembering.md`, `tales/the_family.md` | their successor tales, as `docs/tales/README.md` said they would; two keeper lines were rescued into *The log gossips* and *The spine*. The corpus stays 22 tales in the same order — `docs/tales/` and its `README.md` own the rules now |

**2026-09-11 — the set sheds what it outgrew:**

| gone | folded into |
|---|---|
| `dacru_restructure.md` | `docs/dacru.md` §Open questions (the restructure's named residuals, and its chunk-side asks) |
| `issues_2026-08-28.md` | the per-crate `TO_FIX` files (`app/TO_FIX.md`, `pool/TO_FIX.md`); its release decisions are `docs/talebox_release.md` |
| `lanli_now.md` | `docs/lanli.md` §Open questions (the still-open notes and the screenshot rule; the seam list owns what is built) |
| `review_phase7_2026-09-08.md` | `builder_bench_2026-09-09.md` §4 (the still-open builder/views items, stated inline) and `docs/room.md`; its blockers were fixed and pinned (the mount deadlock `e8ae3967`, person/event `64e8c6ad`, the settle gate `13cf5963`) |

**2026-09-04 / 09-03 / 09-02 — the tales lock-ins:**

| gone | folded into |
|---|---|
| `tales/lunch.md`, `tales/one_of_it.md`, `tales/the_rehearsal.md`, `tales/two_doors.md`, `tales/a_fixture.md`, `tales/the_tales.md` | `docs/tales/` — each was a superseded or consolidated tale, not a plan; the corpus and its `README.md` hold the canon |

**2026-08-26 — the point-in-time triage retires:**

| gone | folded into |
|---|---|
| `app_audit.md`, `app_platform.md` | `app/TO_FIX.md` (the open remainder of the 2026-08-24 audits; the fixed findings' record is git history) |
| `pool_audit.md` | `pool/TO_FIX.md` (the audit's deliberate deferrals; the fixed findings' record is git history) |
| `talebox_mvp.md` | `app/TO_FIX.md` (its open items; the itch it planned is built) |
| `talebox_consolidation.md` | `docs/talebox_implementation.md` (what the code converges to) and the per-crate `TO_FIX` files |
| `talebox_diagrams.md` | `docs/talebox_implementation.md` (the dev-facing overview graph) |
| `routing_plan.md` | the tree: `config/routes.toml` (the table) and `scripts/nginx.nu` (the renderer) |
