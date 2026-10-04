# The timeline — a family that lives anywhere

> **Status: the goal map for the whole tree, replaced 2026-09-11; condensed
> and re-swept 2026-09-26.** This document is the orchestration layer: it
> says what "finished" means, names each goal's proof, and points at the
> plans and ledgers that own the detail — it does not restate them.
> **How the work is done — the gates, the seams, the errors, the sizes — is
> `docs/best_practices.md`, and every wave follows it.** The design of
> record is `docs/family.md` and `docs/replication.md`; where this document
> and those disagree about what a mechanism is, they win. **The docs tree
> has an index: `docs/readme.md`** — every doc, its kind and its status.

The one-sentence trajectory: **the family's data lives on every member box
and answers from any of them; a phone needs a key and nothing else; and
when the mechanisms are done they are proven — on a LAN, in a rucksack,
and on real hardware at a campsite.**

---

## 0. What "done" means

The end state, in sentences the family would say:

1. **A family is a key and one record.** The name is the root public key;
   the record is public, root-signed and monotone; a stale copy is refused,
   a fork resolves itself, and no box re-signs merely to boot.
2. **Every box answers for everything.** Facts replicate by union, every
   replica folds the same facts to the same state, seals carry per-author
   marks, and a dataset's policy —
   `facts` / `blobs` / `write` / `history` / `pin` — decides where the
   bytes go and who may write.
3. **Possession is policy, not architecture.** No dataset has a home. A
   `write = "ridif"` dataset is the one exception the record names, and a
   box that is not the writer carries the fact instead of folding it.
4. **Reachability is the box's own word.** A box announces where it is
   with a reach card; changing networks costs no epoch and no ceremony; a
   phone dials any dialable box and moves on when one is down.
5. **A phone knows a key, never a server.** No URL, no host, no port, no
   `home`, no prefixes in a client's vocabulary. The client stores the root
   key, a cached record, a device key, a session and its journal; it writes
   locally first and drains to whichever box answers.
6. **Nothing is lost, and nothing is silently merged.** A concurrent edit
   returns as exactly one named conflict copy on every replica, derived
   from the losing op; deletes are facts; a disk dying heals to K by the
   placement math alone.
7. **The old world is gone.** `common::stage`, `client::demote`,
   `common::fenced`, dataset prefixes, `foreign()` and page-level 307s are
   deleted — *when their replacement is live*, with `docs/promises.toml`
   restated in the same commits. Blob 307s stay; they are the only "dial
   another box" left.
8. **Day one is seamless.** The library moves in without babysitting; every
   slepau's day-to-day path has no dead end (a forgotten password, a
   deleted note, history, notifications); the voice is warm, casual and
   terse — `first_boot.rs` is the reference.
9. **Every promise is proven.** `docs/promises.toml` all kept, or a
   deliberate deferral re-ratified out loud; `docs/matrix.md`'s floors A and
   B green; each expensive lane (`test fed`, `test e2e`, `test app`) run
   once at the seam it covers; **the camping trip passes on real hardware.**

**The clean-install rule — one time (owner, 2026-09-11).** No installed box
is worth keeping, so this cut's migration is a fresh install: every
spelling, format and key path that predates `family.md` is **deleted**, not
read. It happens once: the record this build writes *is* the `family.md`
record, and from it on **the record is a compatibility floor, not a
frontier** — every later change is additive, newer code always reads a
`family.md`-era record, and older code refuses a newer `format` by name
(`FromTheFuture`).

**The compatibility rule — not yet started (owner, 2026-09-26).** No
backwards compatibility anywhere: no code carries a compatibility clause —
no migration, no grandfathering, no legacy spelling, no reader for a shape
an older build wrote. When a step needs one — a box in the field that must
read older data — that step is recorded **here first**, and only then does
its code read the old shape. Until then a shape change is a clean cut: the
old shape's data is not read, and the box that holds it re-derives,
re-asks or drops it. **One worked case, named:** a box's non-default
settings lived in the savefile and a spine row before `knobs.json`, and
today's reader asks that file and the pool's `knobs` head alone — so an
upgrade re-asks them, and a sign-in the keeper had set to 30 days comes
back as the binary's one (`docs/family_services.md` §knobs).

---

## 1. The camping trip — the acceptance

The finish line is a walkthrough, not a feature list. Real hardware: two
or three boxes (a household and a Pi, at least one blind or drained), two
phones, one kit, no WAN at the campsite. Every item below must already be
a lane, a matrix cell or a scripted checklist by the time the trip runs —
the trip is the human confirmation, never the first time anything is
tested.

1. **Key only.** A phone that has never met the family boots holding only
   the root key (typed, scanned, or embedded in a per-family build), finds
   a box on the campsite LAN, logs in. Nothing was configured but a key.
2. **Any box answers.** The phone talks to whichever box is nearest; that
   box is switched off; the phone moves to the next dialable box and keeps
   working. No queue stalls forever, and a stale cached record is refused
   for rollback and repaired by the first real contact.
3. **Writes anywhere.** Two phones write notes against two different boxes
   while the boxes are parted. On reunion every box folds the same facts to
   identical state, and a concurrent edit to one note appears as exactly
   one conflict copy on every box, named after the losing op.
4. **The address moves.** A box changes networks; no new epoch, no root
   signature. Peers dial it from its reach card when the record's seed
   fails; a phone's cached record is refreshed in passing.
5. **The bytes.** A pin carried the camping photos. One box is unplugged;
   a phone still opens a photo through a 307 to a holder; a blind holder
   serves ciphertext to an enrolled peer and nothing plaintext to a
   browser. When the unplugged box returns, the pool heals back to K.
6. **Custody.** A revocation signed at one box kills the token at the
   other; a lost box's sessions keep working to their TTL; evicting a box
   (one epoch bump) kills every token it ever minted.
7. **The kit.** Blank hardware, the recovery kit and the passphrase card
   resurrect the household; a drill prints what the family would get back
   and writes nothing.
8. **No babysitting.** The safety screen is green, or amber with a
   sentence a person understands; journals drain on their own; conflicts
   land in an inbox a human empties; nothing asks for an admin.
9. **Homecoming.** Back on the WAN: the newest record reaches the
   directory, boxes find each other, blobs heal, everything still agrees,
   and no record was re-signed just to boot.
10. **The quiet check.** No dead ends on any screen; the voice right; every
    promise's cell still green on the trip's own build.

**Gate — the finish line:** §0 checked · `promises.rs` green with only
re-ratified deferrals · the camping trip passed · the drill passed · then
**the family moves in.**

---

## 2. Where we stand (swept 2026-09-26)

- **The engine, the record and the doors are live and matrix-proven.**
  Facts union and fold at every member — chunk's `Relay`, auth's
  `AuthRelay` — a one-writer dataset keeps the mailbox (`lane()` in
  `slepau/talebox/src/union.rs`), a fact carries its committing box's proof
  and adopts in one transaction with its rows, and sealed heads carry
  per-author marks, with the live floor gating every trim
  (`oplog_trim_marks`; matrix `trim_keeps_the_fold`). Floor A carries 25
  cells plus the `#[ignore]`d floor-C soak (`test matrix`, `test matrix
  --soak N`); the fork, the ceiling band and the ownership guard have
  theirs (`fed/tests/matrix.rs`).
- **The cutover is complete (C0–C4).** Prefix routing, `foreign()` and
  page-level 307s are gone — `/x/{id}` resolves locally and a blob's holder
  is the only 307 left. One-writer `stage`/`demote` and `common::fenced`
  **stay**: they are the path `docs/replication.md` step 7 keeps. **G1's
  name rule holds everywhere** — a dataset name is its service's bare name,
  and `media`/`<node>/<service>` are refused like every other retired
  spelling (the compat sweep of 2026-09-26, `docs/timeline.md`'s
  compatibility rule).
- **Discovery landed (W1–W8).** Every box answers `GET /f/<root>` with its
  signed record and takes a successor by the one `Succession` rule; reach
  cards ride beacons and repair a dead seed; the directory carries cards,
  pages under a per-IP governor, and answers a bare key. The **full `test
  fed` run** completed green 2026-09-22 (M1 + five walkthroughs, 62 checks).
- **kurji's op-log trim landed (2026-09-22).** `Fold::fold_over` for
  kurji's schema — the fold of a tail over a checkpoint's base, with the
  ordering witness (`slepau/kurji/src/db/fold.rs`) the state alone cannot
  carry — so `DB::trim_oplog` drops what the fold covers. The property
  test is the gate (`fold_over_is_the_fold_of_prefix_and_tail`) and the
  trim's own cell is `the_trim_drops_the_folded_prefix_once_a_base_covers_it`.
  A disk-pressure trim is still owed on this road — and, since kurji's
  Data *is* the corpus, so is the streaming base install the seal lane's
  capable path names (`common/src/spine/seal.rs`).
- **The client landed (F0–F7, 2026-09-12).** `client::record` verifies and
  projects the signed record; `client::family` boots from a directory or a
  cached record behind the rollback/fork fence; `client::conn` walks the
  dial plan itself (seed, card, relay) with per-box renewal and failover.
  What remains in this lane is the *install* proof, G5's `--bundled` lane.
- **The services folded (waves 1–4), and then some.** vreji, zarci, the
  knobs, progra, tavla, lanli, kurji's records and samn's writer-only log
  are live (`docs/family_services.md`); kurji's bytes half is S0–S3 —
  reads materialize from the pool or answer a one-hop 307, and a delete may
  evict a store copy the pool can restore. **lanli and progra ride every
  node** by default, and **kurji gained a text/pdf converter**
  (`docs/kurji_planner.md` §Extractors, the document rows).
- **The note is fields (2026-09-16).** The grammar lives in one crate
  (`notci`): line 1 is the title, the claim rides the tail block, and
  chunk, dacru's mount, the client, the app and the web all speak v2
  (`docs/notes.md`).
- **tavla is built (P1–P9, 2026-09-16–17).** The room's verbs and doors,
  the transcript and its views, the drawer's search, files in the composer
  (bytes to kurji, ids in the message) and the context wall. §12 of
  `docs/tavla.md` owns what is honestly left; its one red — a `drop` that
  would empty a view — is carried `#[ignore]`d awaiting the product call
  (`docs/matrix.md`, the 2026-09-16 blind hunt).
- **The app and the islands.** The shell boots key-first, keeps the
  journal, the mirror and the drain order, and raises notifications from
  Rust; the islands, the chrome, the gears and the atlas are built
  (`docs/ui/plan.md`, `docs/ui/chrome.md`). Owed here: lane 3's pixels and
  the `--bundled` lane.
- **Health, honestly.** A lib build of the workspace carries **three
  unused-import warnings** (`tavla`'s `conversation/markdown/mod.rs`,
  `chunk`'s `db/dbchunk.rs`, `lanli`'s `db/cache.rs`; read off the `agent
  test talebox --warnings` transcript, 2026-09-26) — against
  `best_practices.md` §9's "fix it or `#[allow]` it with the reason". The
  workspace suite carries a **load-flaky tail** in `talebox::it`
  (`one_binary::a_notes_image_survives…`,
  `tavla_blind::an_upstream_that_never_streams…`,
  `tavla_blind::the_transcript_view_is_seq…`,
  `lanli::the_attic_reads_organized_without_a_byte_fetched`,
  `samn`'s `socket::tests::views_nodes_single`), each passing alone and
  recorded green in `docs/matrix.md`.
- **Unbuilt, in the order the plans name:** `Fold::fold_over` — every
  schema but auth's and kurji's, so their op-logs still trim nothing behind
  a checkpoint — and a disk-pressure trim; the base a restored spine never
  installs (`common/src/init/backup.rs` reaches `Spine::install_base` only
  from tests); G3's `facts = N` offer narrowing
  (`common/src/federation.rs`); zarci's events door and its savefile-row
  migration; samn's `Intake`; floor B (real boxes, per-link weather,
  drivers — `test matrix --cell` still refuses); the pin's mechanism;
  sorcu (M0–M5, not started — the household stock: a shared `Ledger<D>`
  kernel whose maxim is **record reality, gate promises**; no `slepau/sorcu`
  exists, and zarci's spine has neither `Recount` nor `admit`); G8's
  day-one work (lane 3's pixels, the voice audit's seven named sentences
  below, the `family.tale` report line); then the camping trip.
- **Two questions left without a plan to live in:** the **public media
  tier**'s hotlinking and conversion-cost decision — public traffic reaches
  the planner, and the default is originals plus already-cached conversions
  — and the **first seal's throughput on Pi-class hardware** for a multi-GB
  `MEDIA_FOLDER`, which wants measuring on the Pi. A reader owns them now.
- **Unproven by lane:** floor B (never built), the `--bundled` app lanes,
  three-box K−1 recovery, cross-box revocation, and the Android/iOS halves
  — exactly the named absences in `docs/promises.toml`.
- **The voice audit's residue (G8, folded from the voice audit of
  2026-09-12, 2026-09-26).** Seven sentences are still owed — each is
  today's string → the audit's sentence:
	1. `slepau/auth/src/session.rs` — `Your login carries a claim this box can't read: {why} An admin needs to fix it.` → `Something in your login didn't come through: {why} An admin needs to fix it.`
	2. `slepau/auth/src/fed.rs` — `This box has no pool open, so there's nowhere for a family to live yet.` → `This box isn't holding a family's storage yet, so there's nowhere for one to live.`
	3. `slepau/kurji/src/ends.rs` — `Error reading file?` → `Couldn't read that file.`
	4. `slepau/kurji/src/ends.rs` — `File not found: {err}` → `That file isn't here: {err}`
	5. `slepau/chunk/src/ends.rs` — `Not found` → `Nothing here.` (renaming the wire word is a protocol change; this body is not it)
	6. `slepau/talebox/src/status.rs` — the two-line paragraph with `fed/*` and a `{:?}` path → `No activity log yet, so there's nothing to merge. A box that hasn't served yet has none — that's not a fault.`
	7. `pool/src/main.rs` — `Talebox pool — the exit hatch and escrow object #0` → `Talebox pool — copy your data out, and the family's recovery kit.`
  Left by the same audit, not in the seven: the tale-conformance gap
  between `docs/tales/the_exit.md` and `pool/src/exit.rs`'s `ExportReport`.
- **The reviews.** Pass 1 (F1–F7) and pass 2 (F8–F19) are closed except
  pass 1's **F5** (`blobs::materialize`) and **F6** (no W8 matrix row), and
  Q10's one residual stands — the three oversized files
  (`slepau/auth/src/db/spine.rs`, `slepau/talebox/src/fed/node.rs`,
  `pool/src/head.rs`) split on next touch. All 283 `covers` entries in
  `promises.toml` resolve — 282 tests and one `code:` cover — and promise
  17's cover names production machinery rather than a test
  (`code:common/src/node.rs:close_sessions`), which the table says out
  loud: a `code:` cover is the machinery, every other is a test, and a
  promise covered only by machinery has to name the missing test in
  `pending` (`slepau/talebox/tests/it/promises.rs`).

## 3. The goals

Each goal is a promise from §0, the finish line that proves it, and where
the detail lives. **A goal is not done until its proof is green on the
build the camping trip runs.**

- **G1 — One record, one policy.** The record is the only configuration a
  box, service or client reads: every service derives placement, retention
  and write rights from `Doc`; pre-`family.md` names are refused, not
  migrated, while the record itself is read forever; `doc show` says what
  the last sign changed. *Detail:* `docs/family.md`, `docs/doc_format.toml`.
- **G2 — One engine, pure.** Facts replicate by union; every replica folds
  identically; seals carry per-author marks; GC and log trimming are gated
  by live marks; `oplog_trim` refuses to drop what a live mark still needs.
  *Detail:* `docs/replication.md`.
- **G3 — Every service folds.** chunk, auth, vreji, zarci, tavla, kurji,
  samn, progra, lanli and the knobs each have an author-signed fact
  vocabulary and a pure fold per `docs/replication.md`'s merge table —
  append-only union where the data is a series, LWW by `(counter, author)`
  where it is a register, tombstones where it is a delete. No
  member-writable dataset needs a pen; a single-writer dataset still has
  one. *Detail:* `docs/family_services.md`, one section per service.
- **G4 — The client knows a key.** `client` drops `home`, hosts, ports and
  prefixes: it boots from a root key, caches the record with rollback
  rules, dials the record's boxes in order with failover, verifies per-box
  sessions, and drains its journal to whichever box answers. *Detail:*
  `docs/family_client.md`.
- **G5 — The app and the islands.** The Tauri shell boots key-first
  (per-family build, QR or invite), stores the cached record, works
  offline, shows which family a screen belongs to, and speaks the same
  session/record rules as the core; the web islands are served by any box.
  *Finish:* the `--bundled` lane proves it — `cargo tauri dev` is not what
  ships (`app/readme.md`). *Detail:* `docs/family_client.md`,
  `docs/app_testing.md`, `docs/offline.md`.
- **G6 — Discovery.** A directory that can withhold but never lie
  (`GET /f/<key>`, verified `PUT`), opt-in listing, reach cards under
  `talebox-reach-v1` carried by beacons and cached by peers, invites
  `{root, secret, at?}` that work with no address, a relay address for a
  box with no road of its own (lasna), and multi-family as a list of keys.
  *Finish:* acceptance items 1, 2 and 9. *Detail:* `docs/family.md`
  §Finding a family, `docs/family_directory.md`.
- **G7 — The doors.** `/x/{id}` is a local lookup across replicated
  indexes; blob 307s are the only cross-box redirect left; blind stays
  ciphertext-only. **Landed 2026-09-12** (one-writer `stage`/`demote`
  stay, per `docs/replication.md` step 7). *Detail:* `docs/replication.md`
  (the receiver seam, the strip list); `docs/promises.toml`.
- **G8 — Day one is seamless.** The robustness findings closed or
  explicitly *ugly-but-fine*; the library ingests through any door
  unattended; notifications arrive on Android, web and desktop within
  promise 16's budget; kurji's placards and views land; trash, history,
  recovery and revocation each have a road a day-to-day user reaches; the
  voice audit done; no dead ends. **Still owed:** lane 3's pixels
  (`docs/app_testing.md`), the voice audit's seven sentences (listed in
  §2, folded 2026-09-26), the `family.tale` report line the exit tale
  dictates (`pool/src/exit.rs`), promise 17's cross-box revocation leg,
  and the Android device pass the campsite provides. *Detail:*
  `docs/kurji_planner.md`, `docs/dacru.md`, `docs/talebox_plan.md`, the
  `TO_FIX.md` ledgers.
- **G9 — Proof.** Every promise in `docs/promises.toml` names a test in the
  tree or a ratified deferral; floors A and B green (floor C by hand);
  `test fed`, `test e2e` and `test app` run once at the seam they cover;
  the camping checklist automates every item it can. *Finish:* §1's gate.
  *Detail:* `docs/testing.md`, `docs/matrix.md`,
  `slepau/talebox/tests/it/promises.rs`.

---

## 4. The order

Dependency order, not a calendar. The waves landed in this order; what
remains is §2's unbuilt list and G8.

1. **Cutover — the clean cut** (done): delete every compatibility reader
   the clean-install rule names, settle the fact envelope, wire chunk and
   auth.
2. **Discovery + the client** (done, W1–W8 / F0–F7).
3. **The services** (waves 1–4 done 2026-09-11; kurji's bytes half
   remains).
4. **The app and the islands** on top of 2 and 3.
5. **The deletions + promise restatement** (done 2026-09-12).
6. **Day one and the voice** — G8, riding the same waves where it can.
7. **The camping trip**, then the drill, then the family moves in.

**Wave rules.** Every wave follows `docs/best_practices.md`: its gates are
this plan's definition of green, and its rules bind commits and reviews,
not just plans. A wave ends with `agent check`, its tests, `agent fmt` (and
`test matrix` for engine waves), its docs' status lines flipped and
`promises.toml` reconciled in the same commits. One owner per file per
wave. New data-plane work follows the blind rule for its hunt cells
(AGENTS.md); a finding lands in `docs/matrix.md` as a dated entry either
way.

---

## 5. The documents

The record stays `docs/family.md` and the engine stays
`docs/replication.md`. `docs/best_practices.md` is the one standing row:
rules, not a plan, in force now. **A row whose wave has passed is deleted,
not archived** (`docs/best_practices.md` §9); `docs/readme.md` is the map
of what survives and names each folded file so an old citation is not a
dead end.

| doc | owns |
|---|---|
| `docs/best_practices.md` | how the work is done: the gates, one spelling per seam, errors, state, sizes, bytes, tests, dependencies — binding on every wave, commit and review |
| `docs/family_client.md` | the client core and the app: key-first boot, record cache, dialing/failover, sessions, what retires from `conn` |
| `docs/family_directory.md` | `/f/<key>`, listing, reach cards, address-less invites, relays, multi-family |
| `docs/family_services.md` | one section per service: fact vocabulary, merge rule, materialization, migration |
| `docs/family_implementation.md` | **closed** at waves 0–3; kept as the record of that set |
| `docs/replication.md`, `docs/family.md` | amended as findings land (causal fixpoint, op-id tiebreak, marks-by-id, the seal-is-ack correction) |
| `docs/promises.toml`, `docs/matrix.md`, `docs/testing.md` | restated, extended, and given the camping lane as the work lands |
| `docs/readme.md` | the index: every doc, its kind (record, contract, plan, ledger, report) and its status |

**The sweep of 2026-09-16, landed 2026-09-21:** `kurji_hardening.md` and
`builder_bench_2026-09-09.md` folded into `docs/kurji.md` (§Hardening) and
`docs/lanli.md` (§The bench), the two 2026-09-12 code reviews into §2, and
the family plans (`family_cutover.md`, `talebox_federation.md`,
`talebox_family.md`) into the documents that own their live halves — all
then deleted, each named in `docs/readme.md`.

**The consolidation of 2026-09-26:** the nine UI audit reports folded
into `docs/ui/plan.md` §Owed; the UI's federation and interiors docs merged
into `docs/ui/plan.md`; the voice audit of 2026-09-12 (its owed sentences
into §2 here), the sorcu plan and the lanli × smuni hardening plan (its
rulings into `docs/lanli.md`/`docs/smuni.md`) deleted; every other doc
condensed to its contract. `docs/readme.md` is the map.

---

## 6. After (named, so nothing sneaks back in)

- **faces** — all five seams (`docs/faces.md`), and lanli seam 10.
- **sorcu** — M0–M5, not started. The household stock: a shared
  `Ledger<D>` kernel (admit/fold, `Recount`, one gesture = one batch = one
  commit = one ack) whose maxim is **record reality, gate promises** —
  reality is always recorded, only a *promise* (zarci's order, backed by
  stock) is gated. Never a byte-holder or an extractor: receipt photos
  live in kurji, extraction facts in lanli, its own truth a tiny event
  ledger plus a catalog. M0 is where it starts. (Design was the sorcu
  plan, deleted 2026-09-26.)
- **Deeper taste passes** — the ones beyond *solid*.
- macOS/Windows dacru doors (File Provider / Cloud Filter); iOS.
- **Whole-home adoption (`adopt ~`)** — declined 2026-09-07; if it ever
  returns it is a second summit, not a wave.
- Triggered deferrals, unchanged: `parity:k+m` (≥3 households),
  per-household sealing keys, guest pools, passkeys, client↔client
  discovery, pacman PGP signing.
- The optional family-plane handshake (a box proves its key, WebPKI
  becomes a guest-door concern) — a follow-on, not a promise.
- Pool seal-format-bump batch: zeroization + derived subkeys, escrow
  envelope AAD — format-affecting, so they wait together.
