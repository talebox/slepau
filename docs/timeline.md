# The timeline — a family that lives anywhere

> **Status: the goal map for the whole tree, replaced 2026-09-11.** It
> supersedes the 2026-09-06 phase plan. This document is the orchestration
> layer: it says what "finished" means, names each goal's proof, and points
> at the plans and ledgers that own the detail — it does not restate them.
> **How the work is done — the gates, the seams, the errors, the sizes — is
> `docs/best_practices.md`, and every wave follows it.** The design of
> record is `docs/family.md` and `docs/replication.md`; where this document
> and those disagree about what a mechanism is, they win.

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
read — the old-spelling record mirror, the in-band marks key inside
`Applied`, head formats we no longer sign, the shared-key token path,
prefix shims, legacy `box/name` dataset names, entry-shaped union cargo,
the plaintext-backup boot rung — each together with the tests that pin it.
`.tmp/` is wiped, a record is signed once, and any key a first boot needs
is minted anew.

**It happens once.** The record this build writes *is* the `family.md`
record, and from it on **the record is a compatibility floor, not a
frontier**: every later change is additive (new fields with sensible
defaults; `format` rises only when an existing field's meaning changes),
newer code always reads a `family.md`-era record, and older code refuses a
newer `format` by name (`FromTheFuture`) instead of misreading it. The
clean cut retires the pre-`family.md` world; it is not a licence to break
the format again. This supersedes the "old records keep reading" / "the
store keeps reading legacy `box/name` datasets" lines in `family.md` and
`family_implementation.md` **for pre-`family.md` spellings only**.

Explicitly after this: §6.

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

## 2. Where we stand (2026-09-11, evening)

- **Built and proven:** record and policy vocabulary (`c7ff2fd4`), pool
  placement in households and dialable doors (`4c4937ef`), the pure fold
  and per-author marks (`5af0f19e`), chunk's and auth's folds with
  deterministic conflict copies and a roster fold (`459c9f2f`,
  `08228638`), join/first-boot/safety on the new words (waves 1c–1e).
  Matrix floor A carries the engine cells; full workspace tests are green.
- **The cutover landed (C0–C3, `e9b4f5fd`…`e953ec17`):** the clean strip
  removed every pre-`family.md` reader (see below); facts carry a
  committing-box proof (`talebox-fact-v1`) and adopt in one transaction
  with their rows; the live union hop has two lanes — a member-writable
  dataset folds at any member through chunk's `Relay` and auth's
  `AuthRelay`, a one-writer dataset keeps the mailbox — and the beacon
  tick sweeps facts; sealed heads carry per-author marks and the live
  floor gates every trim (`oplog_trim_marks`), with a matrix cell for it.
- **Discovery landed (W1–W7):** every box answers `GET /f/<root>` with its
  signed record and accepts a successor by the one `Succession` rule;
  listing is opt-in and the publisher puts each epoch at
  `TALEBOX_DIRECTORY_PUBLISH`; reach cards (`talebox-reach-v1`) ride
  beacons, cache per box key, and repair a dead seed as addresses to dial;
  the directory carries cards at `/f/{key}/at`; a moved address costs no
  epoch (matrix `address_moves`); invites are `{root, secret, at?}` and
  fold as pending facts (W5/W6, the live join cell green); and a box with
  no road of its own composes its relay into the card (W7).
- **The client landed (F0–F6, 2026-09-11):** `client::record`
  verifies and projects the signed record and renders the family name;
  `client::family` holds `families/<hex root>/…`, boots from a directory
  or a cached record with the rollback/fork fence, and answers the pure
  dial plan (seed, then card, then relay). `client::conn` now walks that
  plan itself — F2 split it, F3 gave it the key-first dial and failover,
  F4 the per-box renewal walk — and the app boots key-first (F5) with a
  family list, a switcher and the spoken name on the status surface (F6).
  Only F7's residue and promise reconciliation remain.
- **Stripped by C0 (landed 2026-09-11):** the compatibility surfaces
  waves 0–3 carried for **pre-`family.md`** data — the record's
  old-spelling mirror and its tests, the in-band marks key inside
  `Applied` (and its custom serde), head formats 1–2, the
  `K_PUBLIC`/`K_SECRET` session path and `K_PRIVATE`, `Doc::owner_of_prefix`
  and `owner_of`'s prefix fallback, legacy dataset names, `Cargo`'s
  `Entry` default, the plaintext-backup boot rung. `Doc::owner_maps`
  stays — its override half is the live single-writer authority
  (`Heads::bind_owners` → `entitled`). **The current-format readers
  stay** — they are the compatibility floor named in the clean-install
  rule.
- **Unbuilt, in the order the plans name:** the client's residue (F7:
  the last old spellings, the promise reconciliation, and the three real
  lanes once at the cutover's deletion seam), the
  deletions (C4: prefix routing/`foreign()`/page 307s/`CLAIM_HOME`, with
  promises 2/6/11/17 restated — gated on `test fed`/`test e2e`/`test app`),
  kurji's bytes reads/307s (S0+S1 landed: originals sealed into the pool,
  the address on the record), W8's
  lane checks/catalog/statuses, G8's day-one work, and the camping trip.
- **The services folded (waves 1–4, 2026-09-11):** vreji, zarci, the knobs,
  progra, tavla, lanli, kurji's records and samn's writer-only log are live
  (`docs/family_services.md`); kurji's bytes half is S0–S3 (originals
  sealed into the pool, reads materializing or answering a one-hop 307,
  a delete evicting a pool-backed store copy); its `fold_over` and a
  disk-pressure trim are owed.
- **Still open from before this plan** (owned by their own ledgers):
  the robustness review's named residuals (the webview pixels lane is
  planned in `docs/app_testing.md`; the voice audit landed with seven
  named violations; the cross-box
  revocation leg waits on a lane run), `promises.toml`'s pendings
  (notably 16's phone-join leg), the kernel-mount and dock-birth
  checklist, and the per-area `TO_FIX.md` ledgers. Phases 0–4 of
  `docs/robustness_2026-09-06.md`, the kurji views/hardening waves and
  `dacru`'s M4 are built.
- **The family range has two committed reviews.** The 2026-09-11 pass
  (its ledger retired; the Q1–Q12 findings are closed or restated here)
  read the admission predicate copied into eight relays, restored marks
  seeded by auth only, the seal lane's corpus-sized `marks()`, the fold's
  order rule repeated in all eight services. Q1–Q8 landed 2026-09-12;
  Q11 (doc claims the code doesn't hold) and Q12 (the warm-cache warning
  gate) are answered; Q10's directory door cost is paid (an in-memory
  index and the per-IP governor; the three oversized files still split on
  next touch); Q9 is closed but for the `Result<_, String>` burn-down.
- **`docs/code_review_2026-09-12.md` (pass 1) came back with no highs:**
  F3 (`media_get`: one `MediaGet` extractor, the S2 arms out) and F4 (ten
  doors, one `governor` builder in `common`) closed 2026-09-12
  (`512178e1`, `5a494bb2`). **`docs/code_review_2026-09-12b.md` (pass 2)
  found 5 medium/7 low;** all code findings are fixed — the drill's second
  spelling and eviction asking `Pool::can_restore` (`2796e140`), one
  verdict module, a lock diet, an all-twin undo and one log open
  (`33ce3647`, `93614a12`). Still open: one `Result<_, String>` in
  `blobs::materialize`, W8's owed `test fed` matrix row, and the audit's
  seven named sentences.
- **C4's deletions landed 2026-09-12:** prefix routing, `foreign()` and
  page 307s are gone (`/x/{id}` resolves locally; a blob's holder is the
  only 307), and the home claim went down to its `node` claim kind, its
  picker and its config row — promises 11/2/6 restated (`c9129b9b`,
  `18ad25b4`, `0fed6d34`). One-writer `stage`/`demote` stay, per
  `replication.md` step 7.
- **The gaps that still cost real money:** kurji's `fold_over` (the
  snapshot road is built; the ordering witness is the work) and its
  disk-pressure trim, G3's offer set, and the day-one robustness work
  still owed (the webview lanes and the voice audit, G8). The engine and discovery are live and matrix-proven;
  everything else is disciplined work the docs already specify.

---

## 3. The goals

Each goal is a promise from §0, the finish line that proves it, and where
the detail lives. **A goal is not done until its proof is green on the
build the camping trip runs.**

### G1 — One record, one policy
The record is the only configuration a box, service or client reads.
**Finish:** every service derives placement, retention and write rights
from `Doc`; one spelling, one reader — pre-`family.md` names are refused,
not migrated, while the `family.md` record itself is read forever (the
clean-install rule); `doc show` says what the last sign changed. **Detail:** `docs/family.md`,
`docs/doc_format.toml`; the residue is named in
`docs/family_implementation.md`.

### G2 — One engine, pure
Facts replicate by union; every replica folds identically; seals carry
per-author marks; GC and log trimming are gated by live marks.
**Finish:** a fact minted at any door lands at any member box, unions
outward, and converges — proven per dataset; `oplog_trim` refuses to drop
what a live mark still needs. **Detail:** `docs/replication.md`; the
receiver seam is `docs/family_cutover.md` (to write).

### G3 — Every service folds
chunk, auth, vreji, zarci, tavla, kurji, samn, progra, lanli and the knobs
each have an author-signed fact vocabulary and a pure fold per
`docs/replication.md`'s merge table — append-only union where the data is
a series, LWW by `(counter, author)` where it is a register, tombstones
where it is a delete. **Finish:** no member-writable dataset needs a pen;
a single-writer dataset still has one. **Detail:**
`docs/family_services.md` (to write), one section per service.

### G4 — The client knows a key
`client` drops `home`, hosts, ports and prefixes: it boots from a root
key, caches the record with rollback rules, dials the record's boxes in
order with failover, verifies per-box sessions, and drains its journal to
whichever box answers. **Finish:** a phone given only a key writes and
reads against any box, and keeps working when one address changes.
**Detail:** `docs/family_client.md` (to write).

### G5 — The app and the islands
The Tauri shell boots key-first (per-family build, QR or invite), stores
the cached record, works offline, shows which family a screen belongs to,
and speaks the same session/record rules as the core. The web islands are
served by any box. **Finish:** the `--bundled` lane proves it — `cargo
tauri dev` is not what ships (`app/readme.md`). **Detail:**
`docs/family_client.md`, `docs/app_testing.md`, `docs/offline.md`.

### G6 — Discovery
A directory that can withhold but never lie (`GET /f/<key>`, verified
`PUT`), opt-in listing, reach cards under `talebox-reach-v1` carried by
beacons and cached by peers, invites `{root, secret, at?}` that work with
no address, a relay address for a box with no road of its own (lasna), and
multi-family as a list of keys. **Finish:** acceptance items 1, 2 and 9.
**Detail:** `docs/family.md` §Finding a family, `docs/family_directory.md`
(to write).

### G7 — The doors
`/x/{id}` is a local lookup across replicated indexes; blob 307s are the
only cross-box redirect left; blind stays ciphertext-only; prefix routing,
`foreign()`, page 307s, `common::stage`, `client::demote` and
`common::fenced` for multi-writer datasets are deleted with promises 2, 6,
11 and 17 restated in the same commits. **Landed 2026-09-12** (routing
and the home claim; one-writer `stage`/`demote` stay, per
`replication.md` step 7): `c9129b9b`, `18ad25b4`, `0fed6d34`, promises
restated in `574b2263`. **Finish:** the deletions wave's lanes green —
`test e2e` and `test app` are; a full `test fed` run is owed.
**Detail:** `docs/family_cutover.md`, `docs/promises.toml`.

### G8 — Day one is seamless
The robustness findings closed or explicitly *ugly-but-fine*; the library
ingests through any door unattended; notifications arrive on Android, web
and desktop within promise 16's budget; kurji's placards and views land;
trash, history, recovery and revocation each have a road a day-to-day user
reaches; the voice audit done; no dead ends. **Landed so far
(2026-09-12):** the restore-drill notification (`1d2c0341`), the safety
screen's test (`web/common/utils/verdict.js` + its cells), promise 9's
takeout shape cell against a real door (`tests/it/takeout.rs`), the
webview seam lane (`web/e2e/webview.test.js`), and the voice audit
(`docs/voice_audit_2026-09-12.md`) with its ceremony/prompt fixes.
**Still owed:** Lane 3's pixels (`docs/app_testing.md`), the audit's
seven named violations and the `family.tale` report line the exit tale
dictates (`pool/src/exit.rs`), promise 17's cross-box revocation leg,
and the Android device pass the campsite provides. **Detail:**
`docs/robustness_2026-09-06.md`, `docs/kurji_planner.md`,
`docs/dacru.md`, `docs/talebox_plan.md`, the `TO_FIX.md` ledgers.

### G9 — Proof
Every promise in `docs/promises.toml` names a test in the tree or a
ratified deferral; `docs/matrix.md` floors A and B green (floor C by
hand); `test fed`, `test e2e` and `test app` run once at the seam they
cover; the camping checklist automates every item it can. **Finish:**
§1's gate. **Detail:** `docs/testing.md`, `docs/matrix.md`,
`slepau/talebox/tests/it/promises.rs`.

---

## 4. The order

Dependency order, not a calendar. A wave ends green — `agent check`, its
tests, `agent fmt`, and for engine waves `test matrix`; the full gate list
and what each gate owes is `docs/best_practices.md` §1 — with its docs'
status lines flipped and `promises.toml` reconciled in the same commits.

1. **Cutover — the clean cut.** First strip, then build: delete every
   compatibility reader the clean-install rule names (they are dead weight
   the moment `.tmp/` is gone), then settle the fact envelope (what a
   replicated `Op` carries to prove its author) and wire chunk and auth: a
   member-writable dataset folds at any door, a single-writer dataset gets
   a mailbox; materialize inside one transaction; marks gate trimming.
   **Unblocks:** the deletions, and G3's shape.
2. **Discovery + the client, in parallel with 1 where files don't touch.**
   Directory and reach cards depend only on the record; the key-first
   client depends on the envelope only for writes. **Unblocks:** camping
   items 1, 2, 4, 9.
3. **The services.** One slice per service against the settled envelope,
   batched in parallel waves; easy series first (vreji, zarci, knobs),
   then tavla, then kurji's records + blobs, then samn's writer-only
   (waves 1–4 all landed 2026-09-11; kurji's bytes half remains).
4. **The app and the islands** on top of 2 and 3.
5. **The deletions + promise restatement** — only now, with the
   replacement live, and gated on `test fed`, `test e2e`, `test app`.
6. **Day one and the voice** — G8, riding the same waves where it can.
7. **The camping trip**, then the drill, then the family moves in.

**Wave rules.** Every wave follows `docs/best_practices.md`: its gates are
this plan's definition of green, and its rules bind commits and reviews,
not just plans. One owner per file per wave; agents do not run git and the
orchestrator commits each seam. New data-plane work follows the blind rule
for its hunt cells (AGENTS.md). A finding lands in `docs/matrix.md` as a
dated entry either way.

---

## 5. The documents

Write these as their wave starts; they are plans, not records — the record
stays `docs/family.md` and the engine stays `docs/replication.md`.
`docs/best_practices.md` is the one standing row: rules, not a plan, in
force now. **A row whose wave has passed is deleted, not archived**,
unless the doc says on its face that it is the record of a closed set
(`docs/best_practices.md` §9) — `docs/family_implementation.md` is the one
example.

| doc | owns |
|---|---|
| `docs/best_practices.md` | how the work is done: the gates, one spelling per seam, errors, state, sizes, bytes, tests, dependencies — binding on every wave, commit and review |
| `docs/family_cutover.md` | the compatibility strip list, the fact envelope, the live receiver, the one-writer mailbox, marks→GC, then the deletions |
| `docs/family_client.md` | the client core and the app: key-first boot, record cache, dialing/failover, sessions, what retires from `conn` |
| `docs/family_directory.md` | `/f/<key>`, listing, reach cards, addresses invites, relays, multi-family |
| `docs/family_services.md` | one section per service: fact vocabulary, merge rule, materialization, migration |
| `docs/family_implementation.md` | **closed** at waves 0–3; kept as the record of that set |
| `docs/replication.md`, `docs/family.md` | amended as findings land (causal fixpoint, op-id tiebreak, marks-by-id, the seal-is-ack correction) |
| `docs/promises.toml`, `docs/matrix.md`, `docs/testing.md` | restated, extended, and given the camping lane as the work lands |

---

## 6. After (named, so nothing sneaks back in)

- **faces** — all five seams (`docs/faces.md`), and lanli seam 10.
- **sorcu** — M0–M5 (`docs/sorcu.md`).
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
