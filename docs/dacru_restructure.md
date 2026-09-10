# dacru — the restructure: solid and fast

> **Status: landed 2026-09-10.** Every wave is built, committed and green —
> see § "What landed" at the foot of this document for the commits, the
> corrections this plan needed, the findings the audit did not have, and what
> was deliberately left. Line numbers below are as of 2026-09-09 and have
> drifted; function names are the durable anchors, and several no longer
> exist because the duplication they named is gone.
>
> Written 2026-09-09 from a full audit of `dacru/` (~22k lines, 28 modules):
> six parallel line-by-line reads (walk verbs / send pipeline / kurji room /
> mount core / tree room + wire / CLI & daemon), cross-checked against each
> other, with every high-severity finding re-verified against the source by
> hand. This document was the single source for the effort — the phases were
> executed by parallel agent tracks with disjoint write sets, one commit per
> track, against a ratified contract of the frozen interfaces below.

The ask: dacru must be **solid** (no data loss, no lies, no wedged mounts)
and **fast** (a mount that never stalls, verbs that scale to a real home
directory). The audit's verdict: the *design* is right — journal-as-ack,
courier-owns-the-wire, bounded waits, content-addressed sends are all real
and mostly tested — but the *implementation grew four times in parallel*.
Four rooms re-implement one room's machinery, two drainers re-implement one
drainer, three files re-implement clash naming, and the verbs re-implement
each other's walks, manifests and receipts. The divergences between the
copies are where the bugs live (a 429 kills `ingest` but not `takeout`;
a refused birth vanishes in kurji but ghosts forever in the tree; adopt
names the *first* duplicate path, send names the *last*). The restructure
is therefore mostly **deduplication with the fixes folded into the merge**:
every family of copies collapses to one implementation, and the one
implementation gets the best behavior any copy had, plus the fixes below.

Numbering used throughout: **C#** content-dedup findings, **D#** code-dedup
families, **R#** robustness findings, **P#** performance findings. Phases
cite these IDs; the IDs cite file:line.

---

## The map — what exists today

### Modules and the binary/lib split

| side | modules | why |
|---|---|---|
| lib (`lib.rs`) | `adopt canon courier drain facets history hosts ingest kurji pin rehearse rules send takeout watch` (+`clock`, `door` cfg(test)) | the talebox `it` suite drives them in real processes |
| binary (`main.rs` mods) | `daemon fs names outbox status sync title tree world` | historical; only `fs` *needs* to be binary-side ("nothing else may drive a FUSE session") |

The split's cost: **World, DacruFs and Syncer are unreachable from the
it-suite** — chunk-room semantics have only in-file unit tests, `sync.rs`
has *zero tests anywhere*. `fuser` is an unconditional dep already
(`dacru/Cargo.toml`), so the move is mechanical (Phase 3, T3b).

### The inode namespace (collision-free, but hand-maintained)

| room | bit | guard |
|---|---|---|
| hosts | `1<<63` (`hosts.rs:41`) | bit63 |
| tree (canon) | `1<<62` (`canon.rs:65`) | bit62 ∧ ¬63 |
| facets | `1<<61` (`facets.rs:48`) | bit61 ∧ ¬(63\|62) |
| chunks door | `1<<60`, single ino (`fs.rs:60-61`) | literal |
| kurji | `1<<59` (`kurji.rs:69`) | bit59 ∧ ¬(63\|62\|61) — **mask omits bit 60**, harmless today, inconsistent |
| world | 1, 2, then 3.. (two inos per note) | fallthrough |

Each room hand-maintains a different exclusion subset; the next room added
is an O(rooms) edit with a silent-collision failure mode. Pinned only by
`canon.rs` "the_rooms_never_share_an_inode" and `facets.rs:594`. No
`alloc_ino` has an overflow assert. → one registry (D1, Phase 2).

### The lock architecture

Six `Arc<Mutex<_>>`: `world`, `hosts`, `tree`, `facets`, `kurji`
(`fs.rs:120-124`) + `Outbox.journal` (`outbox.rs:43`). Rules that hold
today (verified):

- fuser dispatches on **one thread**; each syscall takes one room lock —
  the single nested pair is root `readdir`: world guard alive
  (`fs.rs:1233`) while `tree` locks (`fs.rs:1300, 1306`). No reverse order
  exists anywhere (the sync thread takes only `world`), so no deadlock
  cycle — but nothing *structural* prevents one; a source-scanning lint
  test (`fs.rs:1595-1652`) is the only guard.
- The sync thread takes `world` briefly per event; rooms' wire is the
  courier's own tokio task.
- Room locks **are** held across the courier's bounded wait (≤ `PATIENCE`
  10 s, `courier.rs:65`) on cold listings/blobs — by design (DACRU-2),
  but note every room's syscalls queue behind it (P15).
- **Every acquisition is `.lock().unwrap()`** (77 in fs.rs alone) — one
  panic while holding a lock poisons it and the *other* thread's next
  unwrap kills the mount (R10).

### The data dir — every file, every writer

(The complete table; today these names are scattered string literals in
≥ 8 files — D14.)

| path | writer(s) | format | atomicity today |
|---|---|---|---|
| `token` | login (`main.rs:317`), syncer (`sync.rs:242`), watch refresh (`watch.rs:504`) | string 0600 | tmp+fsync+rename (`secret.rs:77-104`) ✅ |
| `node` | login only (`main.rs:316`) | URL | **plain write** ❌ (R19) |
| `device.key` | `DeviceKey::open` on first use | 32 bytes 0600 | tmp+rename ✅ |
| `cache.json` | syncer flush each loop (`sync.rs:175`) | one JSON map | tmp+fsync+rename ✅ (but whole-file per event — P2) |
| `journal/` | mount (`main.rs:471`) | client journal | fsync/line, tmp+rename compaction ✅ |
| `tree-journal/` + `tree-spool/` | TreeRoom (`drain.rs:76-83`) | journal + spool | ✅ |
| `dock-journal/` + `dock-spool/` | KurjiRoom (`kurji.rs:243-253`) | journal + spool | ✅ |
| `outbox/` | mount (`outbox.rs:34,50`) | journal | fsync **before** the syscall answers ✅ (DACRU-3) |
| `blobs/` (+ `pins` sidecar) | BlobCache: mount, **pin verb**, hosts | content-addressed | `.part`+rename ✅; **two processes race** (R4) |
| `grace.json` | world (`world.rs:1215-1233`) | JSON | **plain write** ❌ (R24) |
| `mountpoint` | mount (`main.rs:508,577`) | path | plain write; honored only while really mounted ✅ |
| `signed_out` | syncer (`sync.rs:191,206`) | unix secs | plain write (tolerable) |
| `ingest/<out_key>/{manifest.jsonl,receipt.txt}` | ingest/watch | JSONL / TSV | manifest tmp+rename (no fsync); **receipt truncate-in-place** ❌ (R8) |
| `takeout/<out_key>/{manifest.jsonl,receipt.txt}` | takeout | same | same ❌ (R8) |
| `watch.json`, `watch-receipt.txt`, `watch-status.json`, per-root `sent.txt` | watch | JSON/text | `write_atomic` ✅ (no fsync) |
| `trash/`, `adopted.json` | adopt | dirs + JSON | rename-swap ✅ / tmp+rename ✅ |

One-shot ↔ mount coordination: **no file locks anywhere.** Safe today
because the only cross-process journal opener (`status`) is read-only and
the journal tolerates torn tails; `rm` goes through the kernel; `history`/
`pin` resolve ids via the mount's xattr. The `pin` verb's second
`BlobCache` over the live dir is the one real race (R4). A future verb
that *writes* a mount-held journal would corrupt — worth a lockfile or a
loud comment (Phase 5).

---

## Deduplication

### C — content dedup: the promise and its holes

What's right (verified): the send lane asks `have` before bytes
(`send.rs:245-263`), the node dedupes uploads `by_hash`
(`client/upload.rs:11-16` — the idempotency backstop for every replay),
`hash_all` reuses recorded hashes for unchanged `(size, mtime)` at the
same rel path (`ingest.rs:584-592`), watch's `sent.txt` mark moves only
after a refusal-free take (`watch.rs:238-244`), and the outbox/journals
fsync before any ack. Kill -9 anywhere resumes without double-*storing*.

The holes:

- **C1 — takeout forgets ids on a wire error and re-crosses every byte.**
  On `Nope::Wire`, `run` writes `hashes_only` (ids discarded,
  `takeout.rs:1176`); next run, `carry` skips a photo only when it
  *remembers an id* (`takeout.rs:993`), so photos the node already holds
  are re-POSTed whole (node dedupes by hash, so no double store — but
  every byte re-crosses a slow link). Root cause: no lookup-record-by-hash
  door; the id is only learnable by re-POSTing. Fix rides Phase 2 T2b
  (persist ids incrementally / trust `have` for skip).
- **C2 — two spellings of the same root make two manifests.** `ingest`
  canonicalizes the root (`ingest.rs:203`); `watch::register` and `adopt`
  use `std::path::absolute` (`watch.rs:92`, `adopt.rs:380`) — a symlinked
  path yields a different `out_key` (`ingest.rs:775-782`), so the same
  tree hashes and books twice. One `rooted()` preamble (D13) fixes it.
- **C3 — replayed tree ops dedupe by name-collision, not hash.** A crash
  between wire-200 and journal-ack re-sends `mkdir`/`link` on remount
  (`drain.rs:272-286`); blobs are content-idempotent but the *entry*
  relies on the node's name-collision refusal. Pin node-side or tolerate
  explicitly (Phase 3 T3a test).
- **C4 — a renamed large file re-hashes fully** (reuse is keyed by rel
  path; no `(size,mtime,ino)` secondary index). Local CPU only — the wire
  dedupes. Accepted cost; note only.
- **C5 — duplicate-content bookkeeping disagrees about the named path**:
  adopt's audit maps hash→*first* path (`adopt.rs:121-125`), send/watch
  map hash→*last* (`send.rs:538-541`, `watch.rs:175-178`). One helper,
  one documented winner (D13).

### D — code dedup: one logic, N copies

The families, each with every copy's location and the behavioral deltas
(deltas are latent bugs; the merged implementation must adopt the best
behavior deliberately):

**D1 — the room machinery ×4** (canon, hosts, kurji, facets — the crate's
biggest duplication, ~700 lines):
- `ask`/`glance` courier translation: `canon.rs:266-292` ≡
  `hosts.rs:163-190` byte-for-byte; reshaped as `Ask<T>` in
  `kurji.rs:154-170` (`NodeCounter`) ≡ `facets.rs:125-141` (`NodeFacets`)
  — *two idioms for one concept*. Delta: canon/hosts count wire calls per
  delivery, kurji per answer.
- Freshness ladder (cold→bounded wait→EAGAIN / held→serve stale+refresh
  behind / fail→log-and-serve) ×7 sites: `kurji.rs:870-894, 1254-1274,
  1343-1370`; `facets.rs:268-307, 369-402`; `hosts.rs:291-314`;
  `canon.rs:464-504` (canon adds a pending-writes local-truth guard —
  keep as wrapper).
- Blob fault-in on `open` (cache.get → `Fetch::Blob` → cache.put with the
  same `CacheError→{ENOSPC,EIO}` map): `canon.rs:818-841`,
  `hosts.rs:394-417`, `kurji.rs:1007-1029` (+`land` 1703-1715),
  `facets.rs:450-483`.
- Read-retry-once + `read_at` ×4: `canon.rs:893-919/969-975`,
  `hosts.rs:423-439/447-453`, `kurji.rs:1037-1064/1717-1723`,
  `facets.rs:488-502/509-516`. **Deliberate policy fork to keep**: kurji
  answers `EBADF` on unopened reads (the crawler rule,
  `kurji.rs:1048-1050`); the others re-fault. facets' doc claims the
  strict rule "verbatim" but its `read` faults in — align doc or code.
- Write buffers `room_for/truncate/write`: `canon.rs:848-890` ≡
  `kurji.rs:1134-1177` **verbatim** (world's `room_for`
  `world.rs:640-647` is a different quota policy — share shape, not
  policy).
- `alloc_ino`/`ino_for_id`: `canon.rs:333-346` ≡ `kurji.rs:752-765`;
  hosts id-keyed (`hosts.rs:194-202`), facets path-keyed
  (`facets.rs:246-254`).
- `settle` fold: `canon.rs:297-321` vs `kurji.rs:710-734` — **delta is
  R7** (kurji forgets a refused birth, canon ghosts it).
- Small helpers: `eio` ×4 (`canon.rs:979`, `hosts.rs:457`,
  `kurji.rs:1734`, `facets.rs:518`), `wont_land` ×2 (`canon.rs:987`,
  `kurji.rs:1742`), `now_ns` ×2 (`canon.rs:597`, `kurji.rs:1725`),
  `check_name` ×2 (`canon.rs:590-595` — **no length cap**;
  `kurji.rs:1071-1081` caps at NAME_MAX), `is_placeholder` ×4, listing
  cache shape `Listing{rows,by_name,fresh}` ×4 (`facets.rs:186-190`,
  `hosts.rs:84-88`, inlined in kurji/canon), consts `FRESH`/`HOLD`/
  `DRAIN_PATIENCE` ×2-3.

**D2 — queue + drainer twins ×2** (~350 lines): `DockQueue`
(`kurji.rs:230-336`) ≡ `TreeQueue` (`drain.rs:59-173`) — open
(journal+quota+spool), push (spool→fsync line→unspool-on-fail),
`take_settled`, `sweep_spool`; drain loops `kurji.rs:356-484` ≡
`drain.rs:200-299` (same `Wake`/`Nudge`, same 5 s→60 s backoff consts,
same parse-fail→Dropped, Done/Refused/Err folds). kurji already imports
`drain::{Nudge, Settled}` (`kurji.rs:61`) — the seam is half-open.
Deltas: **the dock reads spool bytes under the queue lock and POSTs from
a Vec (R3, P5); the tree drainer computes only the path under the lock
and streams** (`drain.rs:337-345`) — the merge takes the tree's shape.
The sweep-vs-birth race regression test exists only tree-side
(`canon.rs:1337-1371`); the dock lacks the test hook — port it.

**D3 — clash naming ×3**: `names.rs::suffixed/truncate` (114-128,
claims-table incumbency, 200-byte cap) vs `kurji.rs::file_name/with_id/
truncate_bytes` (1754-1802, suffix-before-extension, first-seen
incumbency over a **newest-first** wire → R17 remount flip) vs the views
tier's numbered `_2` variant (`kurji.rs:1494-1524`, correct for
same-timestamp photos — keep as a naming *mode*). `truncate` ≡
`truncate_bytes` under two names. Merge into `naming.rs`; migrate kurji's
incumbency to a created-ascending claims table (deliberate behavior
change, own test).

**D4 — fs.rs assembly copy-paste** (~300 lines): six `FileAttr` builders
(`fs.rs:164-274`, ~14 identical fields each); readdir `.`/`..` +
`enumerate().skip(offset)` loop ×3 (`fs.rs:1210-1229, 1242-1255,
1266-1348`); `getxattr` ×5 + `listxattr` ×5 near-identical room blocks
(`fs.rs:1352-1524`) where the only delta is which badges a room wears.
`Entry` defined twice (`world.rs:69-73` ≡ `hosts.rs:64-68`) then
flattened to tuples twice more.

**D5 — HTTP retry loops ×2 + a policy fork ×4**: `takeout.rs::call`
(779-826) ≡ `client/batch.rs::wire::call` (380-428) — same
tries/backoff/patience; **takeout retries 429 with backoff, batch treats
429 as final** (R13) — one 429 kills a whole `ingest` while `takeout`
waits. The kurji dock has *no* retry (journal re-pass is its retry);
the courier has per-door fixed 5 s down-marks. Merge: one
`RetryPolicy` in the client core; drainers keep journal-retry.

**D6 — manifest parsers ×3, writers ×2, same file**: strict
`send::entries_of` (507-512, one bad line kills the send) vs lossy
`ingest::load_manifest` (655-665, bad line silently re-hashes) vs lossy
`takeout::read_manifest` (666-674). `watch::pass_dir` uses **both on the
same file in one pass** (210/213 lossy, 444 strict) — a corrupt line
silently changes the deletion diff *and* hard-fails the send. Writers:
`ingest.rs:669-696` ≡ `takeout.rs:678-688` (tmp+rename, no fsync).

**D7 — receipt writers ×2 + refusal-line arity ×3 + a parser living far
from its writer**: `ingest::write_receipt` (703-755) ≡
`takeout::write_receipt` (690-712) — both **truncate in place** (R8);
`refused\t` lines come in three arities (`send.rs:544-550` 4-field,
`takeout.rs:712` 3-field, `watch.rs:292` 5-field); `adopt::unwindowed`
(262-309) *parses* what ingest *writes* from another file. No escaping
anywhere (R23).

**D8 — the walk skeleton ×2**: `ingest::visit` (350-498) ≡
`takeout::walk` (506-559) — read_dir→Unreadable, sort, stat→receipt,
symlink recorded-never-followed, Special. Deltas: takeout defers subdirs;
**takeout never checks the House** (a mount inside a Takeout dir would be
walked); takeout keeps no mtime for symlinks.

**D9 — CLI verb preamble ×4+**: canonicalize→not-a-dir→wall refusal in
`ingest::run` (202-220), `rehearse::one` (36-54), `rehearse::multi`
(79-102), `takeout::run` (1067-1080), partial in `run_cmd`. Deltas: C2's
absolute-vs-canonicalize; `run_cmd` skips the wall check when
canonicalize fails; rehearse checks readability before the wall, ingest
after — two refusal orders for one situation.

**D10 — token + sign-in ×8, Config builders ×7, Runtime::new ×10**:
`FileToken::new(data.join("token"))` at 8 sites with drifting "Sign in
first" wording (`history.rs:279`, `adopt.rs:403`, `pin.rs:39`,
`ingest.rs:266`, `watch.rs:496`, …); `Config` literals at
`main.rs:234-266`, `history.rs:267-275`, `pin.rs:122-129`,
`send.rs:72-80, 618-624`; `Runtime::new().expect("a tokio runtime")` at
10 production sites (send 131, RepoShelf 626, adopt 442, rehearse 223,
watch 415, history 70/99/134, pin 44, takeout 1131, main 312/519).

**D11 — small pure helpers**: `unique_hashes` ×4 (`send.rs:245-251`,
`adopt.rs:113-119`, `rehearse.rs:214-221`, takeout carriers), hash→path
×4 (C5), atomic-write ×4 (`watch.rs:68-72`, `adopt.rs:73-79`, the two
manifest writers — none fsync), "…and N more" listing ×2
(`adopt.rs:481-516` take-5 vs `shout` take-8), media-extension tables ×2
(`rehearse.rs:393-405` counts mkv, `takeout.rs:147-151` mime-driven —
they disagree), rel-prefix join ×2, base36+run_id ×2
(`takeout.rs:727-747` ≡ `batch.rs:63-88` byte-for-byte, takeout's tail
entropy weaker), `now` secs ×4 (`clock.rs:6`, `sync.rs:543`,
`world.rs:164`, + journal's own), whole-file blake3 one-liners ×2.

**D12 — intentional twins, adequately pinned (keep, but strengthen)**:
`title::standardize` ↔ `common::utils::standardize` (dev-dep test
`title.rs:207-225` — only 9 vectors; widen); `fnv1a` ×3 (`world.rs:178`,
`common/utils.rs:266`, `app core.rs:1330` — each pinned); `hidden`
prompt ↔ `pool::prompt::hidden` (documented "fix both" pact,
`main.rs:272-275`).

**D13 — verb-side helpers named by the fixes**: `rooted()` (D9 + C2),
`wall_or_within()` (R6 — only adopt checks ancestors today,
`adopt.rs:412-415`), `path_of()/unique_hashes()` (C5), `top_n()`.

**D14 — the data-dir table as code**: journal dir names as scattered
literals (`status.rs:211` hardcodes `["journal","tree-journal",
"dock-journal", outbox::DIR]` vs their owners); `"token"` in ≥8 files;
marker names ×3. A renamed dir silently vanishes from `status`.

**D15 — test scaffolding ×3+5**: three hand-rolled loopback HTTP fakes
(`door.rs:50-113` scripted; `send.rs:1064-1117` BusyDoor;
`takeout.rs:1868-1920` stateful FakeNode) parsing head+content-length
identically; `tmp_dir`/`put` fixtures ×5; `sh_git` copied into rehearse
tests despite existing to prevent exactly that (`ingest.rs:796-798`).

---

## R — robustness, ranked

**High — fix in the phase that owns the file:**

- **R1 `dacru rm` deletes any file under a false promise.**
  `main.rs:197-218`: prints "Your node keeps it 30 days", then
  `remove_file`s **any path** — no mount/badge check (contrast
  `history.rs:178-190`). `dacru rm ~/real.txt` permanently deletes a
  plain file. Fix: require the `user.talebox.id` badge (reuse
  `history::id_of`); refuse off-mount paths with honest wording. *(Verified.)*
- **R2 secrets ride out of preserved repos.** `ingest.rs:370-389`: dirty
  files of a preserved git repo are pushed into `w.files` with **no
  `matching_file` (secrets) check** — an untracked, un-ignored `.env`
  rides the manifest and uploads. Fix at the walk seam: route every file
  push through the secrets ladder. *(Verified.)*
- **R3 the dock drainer reads the whole spooled photo under the queue
  lock.** `kurji.rs:431-438` (`let q = queue.lock(); std::fs::read(...)`)
  — every kurji syscall calls `settle()` on the same lock; a 1 GiB birth
  on a slow disk stalls all `stat/ls/open` in `kurji/`. The tree drainer
  is the fix (path under lock, IO outside, streamed —
  `drain.rs:337-345`). *(Verified.)*
- **R4 `dacru pin` races the mount's cache.** `pin.rs:65` opens a second
  `BlobCache` over the live dir; pins live in per-instance memory
  (`blobs.rs:62,231-245`), the sidecar is read only at open — the mount
  can evict a blob the CLI just pinned, and the two instances each spend
  the full quota. Fix in `client/blobs.rs` (re-read the pins sidecar
  before evicting; reconcile used-bytes), not in pin.rs.
- **R5 watch's walls go stale.** `watch.rs:388-409`: the House is
  resolved once before the loop; a mount started (or folder adopted)
  after `watch` began is not a wall on later passes — the walk crosses
  into the live FUSE mount and re-ingests the node's own render until
  restart. Fix: re-resolve the House per pass (it's cheap:
  mountinfo + a few stats).
- **R6 no ancestor wall check outside adopt.** `House::wall` matches the
  exact dir only (`rules.rs:357-366`); only adopt guards
  `root.starts_with(mount)` (`adopt.rs:412-415`). `dacru ingest
  ~/tale/anything` (inside the mount) is accepted → walks FUSE, files a
  duplicate subtree. Fix: `wall_or_within()` in the shared preamble
  (D13), used by ingest/rehearse/watch/takeout.
- **R7 a refused tree birth is a permanent ghost.** `canon.rs:311-317`:
  `Refused/Unreadable` remove `queued_ino` only; the `Node` (id=None)
  stays and `learn` (448-455) re-merges every unlanded local into each
  fresh listing — the view never converges. kurji does it right
  (`forget_birth`, 738-748). Fix in the shared `settle`. *(Verified.)*

**Medium-high:**

- **R8 the receipt — the one cross-service contract file — is written
  non-atomically.** `ingest::write_receipt` (703-755) and takeout's
  (690-712) truncate in place; a kill mid-write leaves a torn receipt
  that (a) suppresses the first-run ceremony forever
  (`first_run`, 192-198), (b) is `adopt::unwindowed`'s parse input, (c)
  is the progra seam. Manifests get tmp+rename; receipts don't. Fix in
  `receipt.rs` via `atomic.rs` (with fsync — see also the manifests,
  which tmp+rename but never fsync: post-power-loss empty file on ext4).
- **R9 the syncer can clobber a save it didn't see.** `sync.rs:409-445`:
  `is_dirty` checked, then **two awaited round trips**, then
  `tree.upsert(note)` with no re-check — a save committed in that window
  gets its tree note overwritten with the older owner version; a third
  save bases off the restored older hash → **manufactured conflict
  fork**. The value-ping path re-checks under one lock
  (`apply_owner_value`, `world.rs:912-924`) — make `refresh` do the
  same. *(Verified.)*
- **R10 lock poisoning = mount death, crate-wide.** All ~100 lock
  acquisitions unwrap; a panic on either thread while holding any lock
  wedges or kills the mount (FUSE thread unwind = process exit =
  stranded kernel mount until `fusermount -u`). No parking_lot in the
  workspace; fix dependency-free: one `lock_ok()` helper that recovers
  via `PoisonError::into_inner` (room state is rebuildable projections;
  the fsync'd journals are the durable truth — recovering is consistent
  with "the ack is the journal"), plus converting the reachable prod
  panics (R-lows below) into errno paths so poison stays rare.

**Medium:**

- **R11 pending ops blank out never-listed dirs.** `canon.rs:472-476`:
  any `pending_count() > 0` manufactures an **empty** listing for a dir
  never fetched — after a crash + offline remount with a leftover queue,
  the whole tree reads `[]` (not EAGAIN); a user re-drops "lost" files →
  duplicate Links. Scope the guard to dirs with pending ops, or answer
  EAGAIN for never-fetched dirs.
- **R12 takeout holds whole files in RAM and floods a dead token.**
  `post` reads the photo whole (`takeout.rs:838`, kept across 4 retries);
  a 401 mid-run keeps uploading every remaining photo's full bytes just
  to collect refusals (1012-1019); nothing refreshes the token
  (watch's `session_token` does, 491-518). Fix by moving to
  `client::media` streaming + refresh-on-401 + abort-run-on-auth-refusal.
- **R13 the 429 fork.** batch treats 429 as final (`batch.rs:403`) → one
  429 kills a whole ingest (`send_blobs`→`send_with?`); takeout backs
  off. Dev-lane limits are real (AGENTS.md). Fix: `RetryPolicy` with
  retry-429 in the client core; ingest adopts it.
- **R14 outbox multi-action push can tear.** `outbox.rs:66-84`: actions
  journal one line at a time; if line k fails (ENOSPC), lines 1..k stay
  and the syncer later carries out the prefix of a write the app was
  told failed. Journal-or-roll-back the batch, or document
  at-least-once-per-action.
- **R15 adopt's quiet-check races its own prompts.** `settled()` runs
  before two unbounded interactive prompts (`adopt.rs:522` vs 563/609);
  files written during think-time are swept to trash unverified. Re-run
  the audit after the final `yes`. Also: a crash between swap and
  `record` (615-621) leaves the window up with no undo record.
- **R16 production quotas are `None`.** `main.rs:428, 444`: tree and
  dock journals are disk-bounded only; the whole ENOSPC design
  (`DACRU-4/5`) fires only on a truly full disk. Wire real quotas.
- **R17 kurji clash incumbency flips across remount.** First-seen wins
  over a newest-first wire (`kurji.rs:816-831`, `counter.rs:320-321`) —
  a remount can silently swap which photo a clean name means; the views
  tier already sorts by `created` (1275). Fix with D3's claims table.
- **R18 a deleted view leaks its dot-files.** `forget_view`
  (`kurji.rs:1322-1335`) removes `texts` keyed by *dir* inos but texts
  are keyed by *dot* inos — no-op; ghost `.librarian`/`.status` answer
  forever; `dot_ino_of` never pruned.
- **R19 partial login/daemon states.** login writes `node` non-atomically
  before the token (`main.rs:315-317`); torn `node` = garbage URL every
  verb dials (`node_url` never validates). Enroll failure is a
  `log::warn` invisible without RUST_LOG; exit 0. Daemon: unit breaks on
  binary paths with spaces (`daemon.rs:53` + service:52, unquoted
  ExecStart); `mount.conf` written before systemd is known present;
  error can point at a file the code just deleted (157-187);
  `write_under` non-atomic; refuses mount-inside-data but not
  data-inside-mount.
- **R20 restore is index-TOCTOU.** `history.rs:136-156`: GET finds step
  n, POST restores **by index**; a concurrent edit shifts n between the
  calls. Needs an `at`-pinned restore door (chunk-side ask) or
  re-verification after.
- **R21 signal/teardown gaps.** Handlers registered on the wire thread
  *after* `Session::new` (`main.rs:487` vs 518-538) — SIGTERM in the
  window = default death, stranded mount (no `AutoUnmount` in options,
  482-486). A wire-thread panic (`Runtime::new().expect`, 519) leaves a
  deaf mount that Ctrl-C then strands. Teardown joins nothing; a
  sync-thread `save_grace` can race `clear_grace` and resurrect
  `grace.json` after unmount.
- **R22 git porcelain quoting loses non-ASCII dirty files.**
  `ingest.rs:372-379`: `git status --porcelain` C-quotes paths;
  `dir.join(name)` stats the quoted literal, fails, `continue` — the
  file neither rides the bundle nor the ingest, silently. Unquote (or
  `-z`) in `git.rs`.
- **R23 receipt injection.** Rel paths ride raw into `\t`/`\n`-delimited
  receipts (writers above; `watch::receipt` 288-293) — a filename with
  `\n` forges lines that `unwindowed` and progra parse. One escaping
  policy in `receipt.rs`.

**Low (fold into whichever phase owns the file):** grace.json plain write
(R24, `world.rs:1230-1232`); kurji learn/settle window mints a duplicate
row + session-long ghost ino (R25, `kurji.rs:798-866`); `rmdir` succeeds
on a dir with grace children (`world.rs:1016-1024`); open fd on a
gallery-deleted record turns EBADF though bytes are cached
(`kurji.rs:854-857`); `wont_land` maps any `Other` IO error to ENOSPC;
takeout `unique.len() - fresh` can underflow on a hostile node answer
(972); `receipt_refusals` opens append-without-create and every caller
swallows the error (`send.rs:542` + `.ok()` at call sites); a dead hash
worker silently drops its file from the manifest (`ingest.rs:638`);
unbounded walk recursion with no (dev,ino) cycle set (non-dacru bind
mounts loop); no data-dir lock across two watch processes; xattr id
buffer fixed at 64 bytes (`history.rs:213`); `Waiting` receivers pruned
lazily (courier `WAITING_TTL` only on next take); orphaned spool files
swept only after an *acked* pass (`drain.rs:295-297` — an empty queue
never sweeps); hostile parent id could hit the `expect` at
`world.rs:811` (audit says invariant-guarded — keep the invariant, add a
debug_assert); status double-counts a line mid-`carry_out`.

**Explicitly verified sound (don't "fix"):** outbox line fsync'd before
the syscall answers and before the nudge; watch sent-mark ordering;
journal compaction tmp+rename with torn-tail tolerance; the rewrite
rm+link fold as **one** journal line; `stays_text` windowed UTF-8
validation incl. offset writes and NUL padding; blobs land `.part`+rename
and are hash-verified; walls matched by (dev,ino); symlinks recorded
never followed; the bounded-wait shape (no condvars, `sync_channel` +
`recv_timeout`, no spurious-wake class).

---

## P — performance, ranked

- **P1 `World::rebuild` is O(notes × children-scan) under the world lock,
  on every mutation *and* every wire event.** `tree.rs::children_of/
  has_children` are full-map scans (127-142); `rebuild`
  (`world.rs:268-333`) calls them per parent, plus two full id-clones and
  a re-sort, and `project` re-scans per member; triggered by every FUSE
  mutation and every ping/ack/pending/resync (`sync.rs:236,257,477,499`).
  A ping storm on a 10k-note tree stalls every chunk-room syscall. Fix:
  a `parent→children` index maintained on upsert/remove in `Tree`, and
  rebuild becomes incremental (dirty-parents only) — the ino-stability
  contract (`inos_of` append-only) already supports it. *(Verified scan.)*
- **P2 `cache.flush()` per sync-loop iteration** serializes + fsyncs the
  whole cache JSON (every note value) on any dirty event
  (`sync.rs:175`). Throttle (interval or dirty-count) and/or split the
  cache file.
- **P3 readdir is O(n²) per directory listing, ×5 rooms.** The kernel
  re-calls readdir per page; every room re-clones its whole listing per
  call (`hosts.rs:367 rows.clone()`, canon 570-584, kurji 930-966,
  facets 424-436) and fs.rs enumerates from 0 with `.skip(offset)`
  (1225, 1344). The kurji-root merge additionally rebuilds a
  `HashSet` of all names per page (1187-1208). Fix in the Room trait:
  `readdir(ino, offset) -> page` serving slices by offset.
- **P4 `World::lookup` is a linear scan of the dir listing**
  (`world.rs:517-520`; `.by-id` = N rows) — O(dir) per path component
  with a 1 s TTL. Add per-dir `by_name` maps (the rooms already have
  them).
- **P5 the kurji hot path**: whole photo in RAM through the drain (R3);
  cache lock held across `put`'s full-file disk write (`land` ×4 twins —
  every `is_placeholder` blocks behind a payload-sized write); a 50k
  counter = 500 paged round trips per 10 s freshness lapse under one
  10 s patience (cold EIO on big counters — `counter.rs:40-45,344`);
  `build_view` rebuilds every Known/row/group/text wholesale per
  refresh (1377-1459); `read` re-opens the blob file per 128 KiB kernel
  read (~8k opens for 1 GiB — hold an fd per open handle, ×4 rooms).
- **P6 takeout wire**: one fresh TCP+TLS per POST/PATCH,
  `connection: close`, strictly serial — 10k photos ≈ 15-20k sequential
  handshakes; whole-body RAM (R12); double read (hash stream, then read
  whole); `pair`'s pass 2 is O(unclaimed × media) with per-pair
  format!/lowercase allocs (301-325) — sort+prefix-scan it. A small
  send-wave (the send lane's `in_flight()=4` proves it) or core
  keep-alive is the big win.
- **P7 watch per pass per root**: the manifest is read/parsed 4× and
  rewritten + receipt rewritten **unconditionally even when nothing
  changed** (`pass_dir` 210-255); `du_all` re-stat-walks every named
  skip dir (a 100k-file node_modules, every 60 s, forever —
  `visit`:451); `git_probe` runs 3-4 subprocesses per repo per pass
  though watch never bundles (`pass_dir` passes `preserve: None`). Fix:
  `ingest()` returns entries+fingerprint (skip rewrite when identical),
  cache skip-dir sizes by (dev,ino,mtime), skip `git_probe` when no
  Preserve.
- **P8 resync is serial**: 2 awaited round trips per stale note
  (`sync.rs:378-383, 415-435`) against rate-limited doors — a cold
  reconnect with M stale notes takes minutes. Batch or pipeline within
  the socket.
- **P9 drain throughput**: one op per round trip, ≤4 dials per Link,
  fresh TCP each (`drain.rs:302-378`); `have` called with a single hash
  despite the slice API (332). Batch haves; reuse the send lane's wave
  where ordering allows.
- **P10 courier `drop_listings` on every tree write** discards **all**
  non-Blob in-flight fetches (RootId/Records too — `canon.rs:523`,
  `courier.rs:192-195`); a write-heavy stream keeps restarting
  refreshes. Scope to the written door.
- **P11 per-op fsync on the FUSE thread is the contract** ("the ack is
  the journal") — keep it; note `cp -r` of N files = 3N fsyncs. If it
  ever matters, group-commit *within one syscall's actions*, never
  across syscalls.
- **P12 status is heavyweight for a polled endpoint**: parses the whole
  cache.json and replays four journals per `--json` poll
  (`status.rs:200-216`). Cheapen: journal shallow counts (stat-based),
  notes-count sidecar.
- **P13 misc allocation churn**: `matching_in` re-splits patterns per
  rule per query (~44 Vecs per directory — precompute); `Entry`→
  `TreeEntry` whole-vec clone (`send.rs:340-349` — make manifest rows
  *be* `batch::TreeEntry`); rehearse's full sort to keep 5; per-page
  String clones (P3); non-`--fast` rehearse hashes the whole tree and
  throws the work away (no manifest write by design — document or write
  it).
- **P14 unpruned session maps**: `nodes/kids/ino_of/fresh`,
  `file_aliases`, `dot_ino_of` grow monotonically (no FUSE `forget`
  implemented). Fine for weeks-long sessions at household scale; add
  `forget` + pruning when convenient (Phase 4 fs.rs).
- **P15 one cold room stalls all rooms up to 10 s** (single fuser
  dispatch thread + lock across bounded wait) — accepted design
  (DACRU-2); the stacked-cold-walk case (flat→facet→views on one lookup
  ≈ 30 s worst, `fs.rs:385-399`) should collapse to one shared deadline.

---

## Target shape

```
client/src/               (grown, owns every wire shape)
  media.rs      NEW: takeout's post/set_date/X-Path, streaming bodies
  batch.rs      +RetryPolicy (retry-429), +run_id_for(door)
  conn.rs       +get_json/post_empty (history's trio), +token-freshness helper
  blobs.rs      +cross-process pin honesty (R4)

dacru/src/
  lib.rs        everything below is lib-side; main.rs = clap + process::exit only
  paths.rs      NEW D14: the whole data-dir table as fns
  fmt.rs        NEW: fmt_bytes/fmt_count/ago/top_n/sign-in line
  atomic.rs     NEW: tmp+fsync+rename writer (one policy)
  clock.rs      grown: now_secs/now_ns/civil/stamp (kills the `now` twins)
  naming.rs     NEW D3: suffix/truncate/claims-table incumbency (+numbered mode)
  session.rs    NEW: require_token/login/enroll/logout/hidden/Config doors
  room/
    mod.rs      NEW D1: Room trait, Meta/Entry, Errands(ask/glance), Mint,
                Hold(buffers), fault_in, read_at, freshness ladder, errno helpers
    queue.rs    NEW D2: SpooledQueue + generic drainer (Carry trait)
  courier.rs    + the outbox drain folded in (sync's carry_out/on_action)
  canon.rs  hosts.rs  kurji.rs  facets.rs    (thin: room logic only)
  world.rs  names.rs  title.rs  tree.rs  outbox.rs  sync.rs  status.rs
                (moved lib-side; tree grows the parent-index)
  fs.rs         binary-side (only the binary drives FUSE): route() + trait
                dispatch, one attr builder, one readdir pager, badge tables
  walk.rs  manifest.rs  receipt.rs  hashing.rs  git.rs   NEW (verb spine)
  ingest.rs  rehearse.rs  adopt.rs  watch.rs  send.rs    (thin verbs)
  takeout/      split: mod.rs (run), plan.rs (pure), wire → client::media
  history.rs  pin.rs  rules.rs  daemon.rs  main.rs  door.rs (shared test door)
```

Dependency directions (enforced by review): `fmt`/`atomic`/`paths`/
`clock`/`naming` are leaves; `manifest`/`receipt`/`hashing`/`git` ←
`walk` ← verbs; `send` may use manifest/receipt/fmt, nothing below may
import `send` or `courier`; `room/` sits above `client` + `courier`;
rooms never import each other; `rules` stays a leaf beside `walk`.
**Anything that speaks a wire shape lives in `client/`** — the design
doc's "write paths are the client core's, full stop" is the law; takeout
is today's only violator.

### Frozen interfaces (tracks build against these; don't renegotiate mid-wave)

```rust
// paths.rs — pure fns, no IO
pub fn token(data: &Path) -> PathBuf;            // + node, device_key, cache,
pub fn journal(data: &Path) -> PathBuf;          //   tree_journal, tree_spool,
/* dock_journal, dock_spool, outbox, blobs, grace, mountpoint, signed_out,
   trash, adopted, watch_registry, watch_receipt, watch_status,
   ingest_dir(data, out_key), takeout_dir(data, out_key) */

// atomic.rs
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()>;          // tmp+fsync+rename+dir-fsync
pub fn write_with(path: &Path, f: impl FnOnce(&mut dyn Write) -> io::Result<()>) -> io::Result<()>;

// manifest.rs — one row type, one parser with a policy
pub type Row = client::batch::TreeEntry;          // rel/kind/size/mtime/blake3 (D6/P13)
pub enum OnBadLine { Fail, SkipCounted }          // returns (rows, skipped)
pub fn read(path: &Path, policy: OnBadLine) -> io::Result<(Vec<Row>, usize)>;
pub fn write(path: &Path, rows: &[Row]) -> io::Result<()>;          // via atomic::write
pub fn fingerprint(rows: &[Row]) -> String;       // hash of canonical serialization, not file bytes
pub fn out_key(root: &Path) -> String;
pub fn unique_hashes(rows: &[Row]) -> Vec<String>;
pub fn path_of(rows: &[Row]) -> HashMap<&str, &str>;                // FIRST path wins, documented

// receipt.rs — writer and parser live together; one escaping policy (R23)
pub fn escape(rel: &str) -> Cow<str>;             // \t \n \\ escaped
pub struct Receipt;                                // write_full (atomic, R8), append_refusals
pub fn parse_unwindowed(text: &str) -> Vec<Unwindowed>;             // adopt's parser, moved here

// walk.rs — one skeleton, callbacks for policy (D8; fixes R2/R6 at one seam)
pub struct Walk<'h> { pub house: &'h House, pub on_receipt: ..., pub on_file: ... }
// every file (incl. git-dirty pushes) routes through rules::matching_file

// naming.rs
pub fn suffixed(base: &str, id: &str, ext_aware: bool) -> String;
pub fn truncate_bytes(name: &str, cap: usize) -> &str;
pub struct Claims;                                 // per-dir incumbency, created-ascending

// room/mod.rs
pub struct Meta {..} pub struct Entry {..}         // the one copy (from hosts.rs)
pub struct Errands { pub fn ask(&mut self, Fetch) -> Result<Landed, i32>;
                     pub fn glance(&mut self, Fetch) -> Option<Landed>; }
pub struct Mint { bit: u64, .. }                   // alloc/of, overflow-asserted
pub struct Hold { .. }                             // room_for/truncate/write/read (EFBIG/ENOSPC)
pub fn fault_in(cache: &Mutex<BlobCache>, hex: &str, ask: impl FnOnce() -> Result<Vec<u8>, i32>) -> Result<PathBuf, i32>;
pub trait Room {                                   // exactly what fs.rs dispatches
  fn attr(&mut self, ino: u64) -> Result<Meta, i32>;
  fn lookup(&mut self, parent: u64, name: &str) -> Result<Meta, i32>;
  fn readdir(&mut self, ino: u64, offset: i64) -> Result<Vec<(u64, FileType, String)>, i32>; // a page
  fn open(&mut self, ino: u64, write: bool, trunc: bool) -> Result<(), i32>;
  fn read(&mut self, ino: u64, offset: u64, size: u32) -> Result<Vec<u8>, i32>;
  fn release(&mut self, ino: u64) -> Result<Option<Action>, i32>;
  fn badges(&self, ino: u64) -> Badges;            // id / pending / placeholder
  // write verbs default to Err(EPERM)/Err(EROFS): create, mkdir, unlink,
  // rmdir, rename, truncate, write
}

// room/queue.rs (D2)
pub struct SpooledQueue<L> { .. }                  // journal+spool pairing, push/unspool/sweep
pub trait Carry { type Item; fn parse(&Entry) -> Option<Item>;
  async fn send(&self, item: &Item, spool_path: Option<&Path>) -> Result<Reply, String>; } // stream, never Vec
pub async fn drain<C: Carry>(..);                  // one loop, one backoff, one sweep discipline

// client additions
pub struct RetryPolicy { pub tries: u32, pub start: Duration, pub retry_429: bool }
pub mod media { pub async fn post_file(..) -> ..; pub async fn set_taken(..) -> ..; } // streaming
pub fn run_id_for(door: &str) -> String;
// conn: pub async fn get_json / post_empty; token-freshness: keep_fresh(data) -> Option<String>
```

Behavior changes to announce when they land (all deliberate): `rm`
refuses off-mount paths (R1); kurji clash incumbency becomes
remount-stable, so *one* remount after upgrade may re-assign suffixes
once (R17/D3); ingest retries 429 instead of dying (R13); refused tree
births disappear from listings (R7); manifest `fingerprint` changes
representation (first watch pass after upgrade re-sends nothing — the
have-protocol answers, but `sent.txt` re-marks); receipts gain escaping
(R23 — parsers updated in the same phase).

---

## The phases — disjoint write sets

Rules of engagement, per AGENTS.md: each wave is one batch of parallel
tracks; **a track owns its write set exclusively for the wave** — nobody
else edits those files; every `pub mod` line a later wave needs is
declared by the wave that owns `lib.rs`; a track landing a fix writes the
red test first, in its own files; commit after each track, merge after
each wave; `agent check dacru && agent test dacru && agent fmt` green at
every commit; the fed lanes are **not** used (dacru talks to one node —
`docs/dacru.md`'s own rule).

### Wave 1 — foundations (3 parallel tracks)

**T1a — the client core grows the missing doors.**
*Write set: `client/src/**` only.*
- `RetryPolicy` on `wire::call` (retry-429 with backoff; keep the 409
  resume body) — D5, R13.
- `client::media`: `post_file` (streaming `Body::Segments`, disposition/
  X-Batch/X-Path — lifted from `takeout.rs:779-873`, whose X_PATH
  comment already admits it belongs here), `set_taken` — R12/P6 enablers.
- `run_id_for(door)` (kills takeout's weak-entropy twin) — D11.
- `conn::get_json/post_empty` (history's trio, `history.rs:286-323`) — D10.
- Token freshness helper (generalize `watch::session_token`
  491-518: due→refresh via device key→persist) — one renewal story for
  mount, watch, and every one-shot.
- `blobs.rs`: cross-process pin honesty — re-read the pins sidecar
  before any eviction; reconcile used-bytes on open — R4.
- Gate: `agent test client`; new tests for retry-429, media streaming
  (loopback door), pin race (two caches, one dir).

**T1b — dacru leaf modules + the session seam.**
*Write set: new files (`paths.rs`, `fmt.rs`, `atomic.rs`, `naming.rs`,
`session.rs`), `lib.rs`, `main.rs`, `clock.rs`, `names.rs`.*
- Create the five modules per the frozen interfaces (D14, D11, D3);
  `clock.rs` absorbs the `now` twins' *definitions* (call sites migrate
  in later waves when their files open).
- `lib.rs` declares every planned module now, including `room/`,
  `room/queue.rs`, `walk.rs`, `manifest.rs`, `receipt.rs`, `hashing.rs`,
  `git.rs`, `takeout/` (empty stubs compile) — this is what keeps later
  waves off `lib.rs`.
- `session.rs`: move `login`/`enroll`/`logout`/`hidden`/`data_dir`/the
  Config builders out of `main.rs` (main keeps clap + exit codes only —
  making the lib doc's claim true); fix login ordering + atomic `node`
  write + validate URL on read; enroll failure becomes a visible line
  and a nonzero exit hint — R19 (login half).
- `rm` grows the badge check (uses `history::id_of`) and honest
  off-mount wording — **R1**.
- `names.rs::suffixed/truncate` delegate to `naming.rs` (no behavior
  change yet).
- Gate: `agent test dacru`; new tests: rm-refuses-off-mount, login
  crash-ordering, paths table completeness (status's journal list ==
  paths' — pins D14's drift).

**T1c — the daemon tells the truth.**
*Write set: `daemon.rs`, `pkg/dacru.service`.*
- Quote/escape the binary path (systemd `%`-escapes too); verify
  systemd presence *before* writing conf/unit; never point an error at
  a file just deleted; `write_under` via tmp+rename (inline, adopts
  `atomic.rs` in wave 2 when both exist); refuse data-inside-mount —
  R19 (daemon half).
- Gate: unit-render tests incl. a path with spaces (immediately pins
  the bug).

### Wave 2 — the two spines (4 parallel tracks, fully disjoint files)

**T2a — the verb spine: walk/manifest/receipt/hashing/git.**
*Write set: `walk.rs`, `manifest.rs`, `receipt.rs`, `hashing.rs`,
`git.rs`, `ingest.rs`, `rehearse.rs`, `watch.rs`, `adopt.rs`,
`rules.rs`.*
- Extract per the frozen interfaces: `visit`/`du_all`/`rel_str` → walk;
  `hash_all`/`hash_file`/`mtime_ns` → hashing (consider
  `update_mmap_rayon` for lone huge files); `Entry`+readers/writers+
  `out_key`+`fingerprint` → manifest (one `Row = TreeEntry`, one policy
  per call site — watch stops mixing strict/lossy on one file — D6);
  `ReceiptLine`+writers+`unwindowed`+escaping → receipt (atomic,
  fsync'd — R8, R23); `GitFacts`/`git_probe`/`git`/`sh_git` → git with
  porcelain unquoting — R22.
- The shared preamble in `rules.rs` (or a small `verb.rs`): `rooted()`
  (canonicalize, one refusal order — C2/D9), `wall_or_within()` — R6;
  the walk routes **every** file push through `matching_file` — R2;
  cycle set by (dev,ino).
- Watch: re-resolve the House per pass — **R5**; skip manifest rewrite
  when fingerprint unchanged; cache skip-dir du by (dev,ino,mtime);
  no `git_probe` without Preserve — P7.
- Adopt: re-audit after the final `yes`; write the adoption record
  before the final rename lands the window (or a staged record) — R15.
- `fmt.rs`/`paths.rs`/`atomic.rs`/`clock.rs` adoption in these files
  while they're open.
- Gate: `agent test dacru` (the rich in-file suites are the safety
  net); new tests: secrets-in-preserved-repo (red first), wall-inside-
  mount refusal for ingest/rehearse/watch, torn-receipt recovery,
  receipt escaping round-trip, porcelain non-ASCII, watch quiet-pass
  writes nothing.

**T2b — send + takeout ride the core.** *(Starts when T2a's manifest/
receipt stubs compile — same wave, sequenced start.)*
*Write set: `send.rs`, `takeout/` (`mod.rs`, `plan.rs`), delete
`takeout.rs`.*
- Split takeout along its own section marks: `plan.rs` pure (kinds,
  pair — rewritten to sort+prefix-scan, facts, plan/walk), `mod.rs` the
  run; the wire half **deleted in favor of `client::media`** (streaming,
  RetryPolicy, refresh-on-401, abort-on-auth-refusal, persist ids
  incrementally so a wire error no longer forgets them) — R12, R13, C1,
  P6; a bounded send-wave (2-4) mirroring `in_flight()`.
- send.rs: swap to manifest/receipt modules; `receipt_refusals` gains
  create+error-surfacing; `hostname` → session/client; `Entry` clone
  loop dies (Row = TreeEntry) — P13; `converge_receipt` gets its first
  test.
- takeout's walk adopts `walk.rs` (House-aware — closes D8's hole).
- Gate: `agent test dacru` (the three FakeNode e2e tests must survive
  the split unchanged); new: 401-mid-run aborts cheaply, wire-error
  resume re-sends nothing the node holds.

**T2c — the room core + the read-only rooms.**
*Write set: `room/mod.rs`, `canon.rs`, `hosts.rs`, `courier.rs`,
`door.rs`.*
- Build `room/mod.rs` per the frozen interface; canon and hosts adopt
  (Errands, Mint, Hold, fault_in, read_at, freshness ladder, errno
  helpers, the one Meta/Entry). Public APIs of canon/hosts stay
  compatible so `fs.rs` doesn't change this wave.
- canon fixes while open: refused/unreadable births forgotten from the
  view — **R7** (kurji's semantics, red test: refused-then-relist);
  pending-guard scoped so never-listed dirs answer EAGAIN, not `[]` —
  R11; `check_name` gains the length cap; `drop_listings` scoped to the
  written door — P10; sweep runs on empty-queue passes too (orphan
  spool GC).
- courier: `Errands` lives here; eager `Waiting` pruning; the
  stacked-cold-walk shared deadline — P15.
- `door.rs` becomes the one test door (request framer shared;
  send/takeout fakes migrate when convenient) — D15.
- Gate: `agent test dacru`; canon's 13 + hosts' 2 must pass unchanged
  except the two deliberate changes (R7, R11) whose tests flip red→green.

**T2d — world/sync correctness + the hot loop.**
*Write set: `world.rs`, `tree.rs`, `sync.rs`, `outbox.rs`, `title.rs`.*
- `Tree` grows the `parent→children` index (upsert/remove maintain it);
  `rebuild` goes incremental (dirty-parents only) — **P1**; per-dir
  `by_name` for `World::lookup` — P4.
- `refresh` re-checks dirty under one lock before `upsert` (the
  `apply_owner_value` shape) — **R9**; ack-clears-dirty audited against
  the outbox (one bit per id vs several queued lines — count, don't
  flag).
- `save_grace` via `atomic.rs` — R24; `rmdir` sees grace children;
  flush throttle — P2; resync pipelined per socket — P8; outbox batch
  push journal-or-rollback — R14; token fan-out single path;
  `stays_text` shrink-truncate mid-char case pinned.
- `title.rs` standardize pin widened (property test over codepoint
  classes) — D12.
- Gate: `agent test dacru` (world's 40 tests are the contract); new:
  refresh-vs-save race (loom-style interleave or injected await),
  incremental-rebuild equivalence (old rebuild as oracle over random
  op sequences).

### Wave 3 — the write rooms + the lib move (2 parallel tracks)

**T3a — kurji + facets adopt the core; one drainer.**
*Write set: `kurji.rs`, `facets.rs`, `drain.rs`, `room/queue.rs`,
`pin.rs`.*
- `SpooledQueue` + generic `drain` in `room/queue.rs` (from
  `drain.rs`/`DockQueue`); the dock's send becomes the tree's shape:
  path under lock, **stream from the spool, never a Vec** — **R3**, P5;
  port the sweep-race test to the dock; `Carry::send` for the tree keeps
  the have→blobs→rm→link order; batch `have`s — P9.
- kurji/facets adopt Errands/Mint/Hold/fault_in/freshness; the `Ask`
  idiom retires into `Errands` — D1.
- kurji fixes while open: incumbency via `naming::Claims` fed
  created-ascending — **R17** (announce the one-time suffix
  re-assignment); `forget_view` prunes dot-inos/texts — R18; the
  learn/settle duplicate-row window closed (settle before learn merges,
  or dedupe by id at merge) — R25; deleted-open records keep serving
  cached bytes until release (POSIX) — low; `wont_land` stops mapping
  every `Other` to ENOSPC; fd held per open handle — P5; counter
  refresh honors paging deadlines per page, not per walk — P5.
- pin.rs rides T1a's honest blobs (drop the local workaround comments).
- Gate: `agent test dacru` — the thirteen + views suite green; new:
  drain-vs-syscall concurrency (a slow spool read never blocks attr),
  remount incumbency stability, view deletion leaves nothing.

**T3b — the binary/lib unification.**
*Write set: `lib.rs`, `main.rs`, and the moved files: `world.rs`,
`sync.rs`, `names.rs`, `title.rs`, `tree.rs`, `outbox.rs`, `status.rs`.*
*(Sequenced after T2d merged; disjoint from T3a.)*
- Move the seven modules lib-side (`mod`→`pub mod`, path fixes; zero
  behavior). `status.rs` sheds its binary-only imports via `paths.rs`;
  gather cheapens (journal shallow counts, notes-count sidecar) — P12.
- Open the it-suite lane: a `mount_world.rs`-style suite in
  `slepau/talebox/tests/it/` driving World+Syncer against a real node
  (the hosts pattern) — sync.rs's first tests beyond T2d's.
- Gate: `agent test dacru`, `agent test talebox mount_` (the existing
  mount suites), plus the new world/sync lane.

### Wave 4 — the dispatcher + the wire fold (2 parallel tracks)

**T4a — fs.rs speaks the trait; main.rs assembles cleanly.**
*Write set: `fs.rs`, `main.rs`.*
- `route(ino) -> Route` written once; syscalls dispatch through the
  Room trait; one attr builder + badge tables kill the ×6/×10
  duplication — D4; readdir pages by offset (rooms already serve
  pages after T2c/T3a) — **P3**; the kurji-root merge stops rebuilding
  per page; implement `forget` + pruning — P14; the re-lock lint test
  retires in favor of the structural rule (one lock per dispatch,
  taken in `route`'s arm).
- main.rs: signals registered before `Session::new` (or
  `AutoUnmount` added); wire-thread panic → mount notified (badge +
  stderr) and unmount attempted; teardown joins the sync thread with a
  shutdown signal; `clear_grace` ordered after the join — **R21**; real
  quotas wired (`Some(...)` for tree/dock journals, sized off the blob
  quota) — **R16**.
- Gate: `agent test dacru`; a kernel-mount smoke against `dev up`
  (manual or the it-suite's mount lane): `ls -R`, editor torture,
  kill -9 the node mid-edit, Ctrl-C unmounts.

**T4b — the syncer sheds its wire.**
*Write set: `sync.rs`, `courier.rs`, `history.rs`.*
- `carry_out`/`on_action` fold into the courier as the third drain
  (`Errand` beside Queue/Dock — the outbox nudge on reconnect covers
  the dock too, which today waits out its own backoff); the raw
  `conn::delete_json` goes behind a verb; head-of-line delete blocking
  bounded (retry ladder per line, not per queue).
- history.rs adopts `conn::get_json/post_empty` (T1a) and the
  token-freshness helper; `restore` re-verifies the step (`at` match)
  after POST until an `at`-pinned door exists chunk-side — R20 (file a
  one-line ask in `docs/dacru.md` §chunk-side for the pinned door).
- Gate: `agent test dacru`; outbox ordering tests still green; new:
  reconnect nudges both drains.

### Wave 5 — hardening sweep + the paper trail (2 tracks, sequenced)

**T5a — poison-proofing and panic conversion.** *(One track, owns the
whole crate briefly — it's mechanical.)*
- `lock_ok()` (PoisonError::into_inner + one log line) replaces every
  `.lock().unwrap()` — **R10**; the ten `Runtime::new().expect` collapse
  into `session::block_on` with a friendly line — D10; remaining
  reachable prod panics (audit list: `world.rs:811` debug_assert,
  takeout underflow, hash-worker drop → receipt line) become errno/
  receipt paths.
- Gate: `agent check` (workspace), `agent test dacru`, `agent fmt`; a
  panic-injection test per thread (drainer panics → next syscall still
  answers).

**T5b — docs + proof.**
*Write set: `docs/dacru.md`, `docs/anchor.md`, this file.*
- Update statuses; record the announced behavior changes; mark each R#/
  P#/C#/D# resolved-by-phase in this doc's table (below); note the
  chunk-side asks (at-pinned restore; node-side link replay semantics —
  C3).
- Final gates, in cost order: `agent test client` → `agent test dacru`
  → `agent test talebox mount_` lanes → `cargo test --workspace` → one
  manual kernel-mount session against `dev up` (editor torture +
  `takeout` fixture + `watch --once`). **No fed/e2e lanes** — dacru
  talks to one node.

### Findings → phases

| wave.track | resolves |
|---|---|
| 1a | R4 R13(core) C1(enabler) D5 D10(part) D11(run_id) |
| 1b | R1 R19(login) D3(def) D10(part) D14 |
| 1c | R19(daemon) |
| 2a | R2 R5 R6 R8 R15 R22 R23 C2 C5 D6 D7 D8 D9 D11 D13 P7 P13(part) |
| 2b | R12 R13(adopt) C1 D5 D6(send) P6 P13(TreeEntry) |
| 2c | R7 R11 D1(canon/hosts) D15 P10 P15 |
| 2d | R9 R14 R24 D12 P1 P2 P4 P8 |
| 3a | R3 R17 R18 R25 C3(test) D1(kurji/facets) D2 D3(adopt) P5 P9 |
| 3b | P12 (+ the it-suite lane for world/sync) |
| 4a | R16 R21 D4 P3 P14 |
| 4b | R20(mitigation) + courier fold |
| 5a | R10 + panic conversion |
| 5b | paper trail |

Deliberately untouched: per-op fsync (P11 — the contract), the EBADF
crawler rule (policy, kept), `hidden`'s twin pact (D12), macOS/Windows
doors, the daemon's M4 scope, whole-home adoption (declined 2026-09-07).

---

## What landed — 2026-09-10

Twelve tracks over five waves, one commit each, every track gated on
`agent check` + `agent test dacru` + `agent fmt` and the four it-suites that
drive dacru. Tests: **dacru 198 → 376** (340 lib + 36 bin), **client 189 → 222**
(with `conn`), zero warnings, zero `.lock().unwrap()` left in production.

| commit | track | what |
|---|---|---|
| `c52438cd` | 1a | client: `RetryPolicy` (retry-429), `client::media` streaming, conn doors, honest pins |
| `ead1899b` | 1b | the leaf layer (paths/atomic/fmt/naming/session), R1, R19's login half |
| `0c07bc03` | 1c | daemon: settle before apply, a quoted `ExecStart`, both nestings refused |
| `a3018d6d` | 2b | takeout split; its wire half deleted for `client::media` |
| `57103762` | 2c | the room core; canon + hosts adopt it |
| `519deee2` | 2a | the verb spine (walk/manifest/receipt/hashing/git) + twelve fixes |
| `4aa90f35` | 2d | the incremental projection; R9 closed |
| `04992d16` | 3a | one queue, one drainer; R3 closed; kurji + facets adopt the core |
| `394ccc11` | 3b | seven modules lib-side; the `mount_world` lane; status P12 + D14 |
| `32bf2f51` | 4c | one answer taxonomy; the counter's patience per ask; `journal::pending_in` |
| `f6c1eb3f` | 4a | fs.rs the dispatcher; paged readdir; `forget`; R21 teardown; R16 quotas |
| `4bd3c85f` | 4b | the syncer sheds its wire; five real bugs stop flickering; R20 |
| `5e40ab79` | 5c | the tail: the refused-push hole, the fd per read, the lock across a write |
| `d266d1c3` | 5a | poison-proofing crate-wide; the D10/D11/D14/D15 tails |

Two tracks the plan did not have: **4c** (the client-side work waves 2-3 handed
off, including a regression wave 3 introduced) and **5c** (the items each track
located precisely but could not reach, because the fix spanned files it did not
own). Both were made from tracks' own handoff reports.

### What a user notices (release-note material)

**Things that used to go wrong and now don't.** A note born on this device no
longer blinks out of its folder before the owner answers; a file you delete no
longer comes back for a beat while the delete is on the wire; a note's filename
no longer flips back and forth as edits arrive from another device; a remount can
no longer silently swap which photo a clean name means; a big photo library no
longer reads as an empty `kurji/`; a gigabyte landing in `kurji/` no longer stops
the room answering `ls`; an edit made in the same second as the last one this
mount saw is no longer missed across an offline window; a save the queue refuses
no longer leaves that note quietly refusing the owner's updates forever; a photo
the node timed out reading stays in the queue instead of disappearing; a dirty
file whose name git quotes (a plain space is enough) is no longer silently
dropped from both the bundle and the ingest; a secret in a preserved repo's
uncommitted work stays home; and a panic no longer strands the mount.

**Things that behave differently on purpose.** `dacru rm` refuses a path that
isn't wearing the mount's badge (it used to delete anything you named while
promising your node kept it 30 days). `dacru takeout` stops when your session
runs out instead of grinding to the end collecting refusals, and carries `.cr3`,
`.raw` and `.m2ts` now. `ingest` waits out a 429 instead of dying. Every folder
verb refuses a folder inside your own mount or dacru's data dir. `watch`
re-finds its walls every pass and writes nothing at all on a quiet pass. `adopt`
re-checks for writers after the last `yes`. A tree op the node refuses disappears
from the listing instead of haunting it until remount; an offline remount over a
leftover queue says "still coming" rather than showing an empty tree. A login
that can't name this device says so and exits 2. `dacru daemon` refuses and
writes nothing where it used to half-succeed. `dacru restore` makes two more
round trips and refuses to claim success if someone else wrote while it looked.
`dacru status` no longer double-counts a save riding two queues, keeps a
`cache.count` beside the cache, and can no longer rewrite a journal the mount is
appending to. Both write queues are bounded, so a runaway queue is a visible
ENOSPC. A reconnect sends queued photos at once instead of waiting out the dock's
own backoff. Receipts are escaped, so parsers must unescape. **One remount after
upgrade may re-assign kurji suffixes once** (R17), and the first watch pass
re-marks `sent.txt` without re-sending anything.

### Corrections this plan needed

- **"Refresh the token on 401" is wrong.** An expired session is a **403** on
  kurji's doors — auth resolves a run-out token to `public` and the drop door
  says "Public isn't allowed to upload." 401 means only that the box could not
  read the token at all. Any lane that "handles 401" needs the same reading.
- **R22 is worse than audited.** `git status --porcelain` quotes a plain
  **space**, so `my notes.txt` was silently lost from both the bundle and the
  ingest — not just non-ASCII names.
- **P7's "no `git_probe` without a Preserve" is wrong as written.** watch and
  rehearse pass `preserve: None`, and the ladder *skips* a repo that has a
  remote — so skipping the probe would ingest every remote-backed repo's whole
  working tree. The intent (ask `git remote` first, stop there when there is no
  upstream and no bundle to make) is what landed.
- **The rooms' inherent `readdir`/`open`/`release` shims must not be deleted**
  after fs.rs dispatches through the trait: they are the talebox it-suite's API
  for driving a room without a kernel.
- **`AutoUnmount` is not an option for R21.** fuser refuses it unless the acl is
  not Owner — i.e. it demands `allow_other`, which would let every account on
  the box read the user's notes. Signals are registered before the mount instead.
- **The ack-clears-dirty recipe (increment on push, decrement on ack) would
  reintroduce a worse bug.** The core's journal coalesces same-resource writes,
  so N queued lines for one note produce **one** ack; decrementing once per ack
  leaves the count at N-1 forever, and a note stuck dirty forever is exactly the
  harm 5c's other fix removes. The right model decrements when a line is *handed
  to the core*, plus a separate "the core holds one" flag, `is_dirty` being the
  OR of the two — and it needs the count seeded from the outbox at boot. Left
  for its own pass; see "Residuals".
- **facets' "verbatim" doc claim was moot**: it inherits from hosts, whose
  `read` also faults in. The strict EBADF rule is the dock's alone.

### Findings the audit did not have (all found and fixed here)

- **The full rebuild never reached a fixed point.** A leftover name was recorded
  for a name another note already held, which reserved the stem, which suffixed
  that note on the next event, which recorded the name back — so a note's
  filename flipped back and forth as edits arrived from another device. Found by
  keeping the old rebuild as a test oracle for the incremental one (2d).
- **Which note kept a clean name depended on a hash seed**, so a remount could
  answer differently (2d).
- **408 was the only status the core's three answer-classifiers disagreed
  about**; when the dock moved onto `client::media` in wave 3, a photo the node
  timed out reading was dropped instead of retried (3a found, 4c fixed).
- **A note born here blinked out of its folder.** `on_pending` read absence from
  the core's pending list as the owner having answered — but the list cannot name
  a write it has not been given yet, and the resync's dead sweep then treated the
  note as deleted (3b found, 4b fixed).
- **A delete in flight could be resurrected**, twice over: by an owner fetch
  already in the air, and by a resync started after the unlink (3b/4b).
- **A swept note stayed listed** for the whole length of a resync's refreshes.
- **An edit made in the same wall-clock second was never re-asked** on reconnect
  (`is_fresh` compares `modified`, so equality read as "nothing moved").
- **A save the outbox refused left the note dirty for the life of the mount** —
  readable, but turning away every one of the owner's updates, with nothing left
  that could clear it. Wave 4's (correct) edge-triggered `on_pending` removed the
  accident that had been papering over it (5c).
- `outbox::push` mapped every non-`StorageFull` error to EIO, so a full queue
  reached programs as an IO error (4c).
- **`mount_` was failing 1-in-3 and the flake was two of these bugs**; it ran 16
  consecutive times clean after 4b.

### Residuals — known, named, not fixed

- **The ack-clears-dirty hole**, narrowed: with commit→push atomic, an answer can
  no longer land between the world's decision and the queued line. What remains
  needs a note with two queued lines where the first is acked while the second is
  stuck; in the single-device case it shows as a flicker, not a fork. The model
  the fix needs is written down above.
- **No keep-alive** (P6's other half): `conn::send_body` dials fresh with
  `connection: close`, so takeout pays a handshake per file. Building it means a
  real response-body parser (content-length *and* chunked) and a pooled stream —
  the connection pool this effort declined to build on spec.
- **blake3's `update_mmap_rayon`** not adopted: it needs `mmap`+`rayon` features
  and memmap2 in the root manifest. The hash pass is already thread-parallel
  across files; the per-file buffer widened to 256 KiB instead.
- **The blob quota is honest, not exact.** Two processes that never feel pressure
  can each land up to their own belief of the quota; the first eviction pass
  trims the directory to the truth. Closing it needs a scan before every land
  (too slow) or new shared on-disk state (rejected).
- **A root listing truncated at the page wall still looks whole to the flat
  room**: `counter::records()` drops `complete`. Closing it needs
  `Landed::Records` to carry a `Listing` — courier plus room, not client.
- **One `unreachable!` stands on the FUSE thread** by design: `DacruFs::room`'s
  `Bit::Chunks | Bit::World` arm, a genuine `route()` invariant with a test
  pinning it.
- **No it-suite drives a dock birth against a real node**; the drop-door swap is
  covered by an in-crate scripted door only.
- **No kernel mount was exercised** by any track. The manual gate is in this
  effort's final report and should be run before a release.

### Chunk-side asks this effort raises

- **An `at`-pinned restore door.** `POST /chunk/history/<id>/<n>` restores by
  position, and a write landing between the client's read of the list and its
  POST shifts every position — so the node puts back the version *next to* the
  one the person picked, silently. dacru mitigates by comparing the step's words
  before and the note's words after, which costs two round trips and can only
  report the mix-up after it happened. The door that closes it takes the step's
  `at` (or an opaque step id) and refuses when it no longer names that step.
- **Carry the journal's op id on the tree write doors**, the way uploads already
  carry `x-talebox-op`. A crash between the node's 200 and our own ack re-sends
  `mkdir`/`link` on the next mount; blobs are content-addressed so the bytes are
  free, but the *entry* is deduped only by the node's name-collision refusal.
  That behavior is now pinned by a test (C3) rather than assumed.
