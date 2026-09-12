# Code review — 2026-09-12b

Scope: commits `88f0819f..88b9aada` (fourteen), the window after pass 1's
`docs/code_review_2026-09-12.md`. Read-only: the diffs, the tree at HEAD, the
docs those commits restate. The findings continue pass 1's numbering — F5 and
F6 are still open, so a fresh "F1" would be a second finding with the first
one's name.

## Closed since pass 1

- **F1, the services banner** — `634789ee` dropped "reads/307s owed" and
  `574b2263` restated the owed list as the trim and `fold_over`. The slice
  number is now behind (F11).
- **F2, the timeline's Q9 residue** — restated: Q9 closed but for the
  `Result<_, String>` burn-down, kurji's gap is `fold_over`/the trim. Two
  neighbouring summaries it did not reach are stale (F12).
- **F3, `media_get`** — `5a494bb2`: one `MediaGet` extractor (nine parameters
  to one), `restore_from_pool` and `holder_redirect` lifted out; the function
  is 520 lines (130–649) and `docs/best_practices.md:100` now names it a
  witness. The planner ladder is the next split.
- **F4, the governor** — `512178e1`: `common::utils::governor`. Nine call
  sites in seven services, and no `GovernorConfigBuilder` survives outside
  `common` (grepped `**/*.rs`). Closed.
- **F5 still open** — `blobs::materialize` was not touched, and no new
  library-level `Result<_, String>` landed this window.
- **F6 still open** — no `docs/matrix.md` entry; `docs/family_directory.md:623-627`
  now says the run stopped by hand and the row waits, which is honest.
- **F7 drifted** — `634789ee` set 211, which was exact; the takeout cell made
  it 212. A new low (F15).
- **New work:** C4's deletions (prefix routing/`foreign()`/`Route::Owner`, the
  home claim down to its config row and `node` claim kind), kurji's S3 (undo
  asks `fare`; a delete may evict a pool-backed copy; `verify` spares it), the
  drill-due arm and its `node_drill` record, `verdict.js` and its cells, the
  takeout shape cell, and the push same-second fix.

**Checked and honest:** the eviction tests pass (`agent test kurji`,
filtered to `a_pool_backed_blob` and `verify_spares`); the drill arm's edge
discipline is right — one phone per entry, boot patience, held-due silent
(`pulse.rs:228-243`, and `agent test vreji pulse::` is green); the promises
guard passes (`agent test talebox promises::`), so every cover added this
window resolves; the push suite is green and the new test is isolated under
nextest (one process per test, and no other test touches
`PUSH_PATH`/`registrations()`); the extraction left no stale props in
`Verdict.svelte` (`tone[`, `rest_pass` grep clean — the twin is in the other
island, F13); `docs/notifications.md`'s drill paragraph matches the code;
`family_directory.md`'s run record does not overclaim.

## Findings

### F8 — The documented drill writes no `node_drill` (medium)

- Where: `docs/talebox_recovery.md:8-10` (the `talebox`/`pool` spellings are
  the same) and `:212` (`pool drill --kit …`); `slepau/talebox/src/main.rs:127-136`;
  `pool/src/main.rs:28`.
- What: the row is written only by the talebox bin's dispatch. The standalone
  `pool` shim — recovery.md's own spelling, and the binary release scripts use
  for `export`/`verify` — drops the report, so a drill run that way leaves no
  evidence. `pulse::drill_due` (`pulse.rs:280-291`) keeps saying due forever:
  one phone a year with no way to clear it but a second drill through the
  other binary. `pool/src/cli.rs:459-465` knows; the user docs and promise 16's
  pending do not.
- Fix: write the row from `pool::cli::run` when a log is reachable, or say in
  `recovery.md` that the yearly drill is `talebox drill` and why.

### F9 — Eviction is authorized by a stat, not by a restore (medium)

- Where: `slepau/kurji/src/db/def.rs:1297-1330` (`evictable` asks
  `pool.store().has(&a)`), `:1268-1281` (`release_blob`), `pool/src/store.rs:53`
  (`has` = `path_of(address).is_file()`), `pool/src/lib.rs:1412-1427` (a restore
  needs the manifest **and every chunk**), `slepau/kurji/src/db/blobs.rs:298-366`
  (`materialize` refuses a chunk the pool can't produce).
- What: the doc says "each of them can re-materialize it", but the check is
  that the manifest's file exists. A torn `pool import`, a rotted chunk or a
  half-run heal leaves the manifest without its chunks, and the store's last
  copy is unlinked on a false green; the read after fails in `materialize` and
  the bytes are gone. `fare`'s `Restore` arm has the same proof, but there the
  store copy is still the fallback — eviction removes it. (The walk is also
  O(records) per delete of a shared blob, not per batch as the doc says:
  `release_blob` short-circuits only when no record holds the hash.)
- Fix: ask a restorability question before condemning — parse the manifest and
  stat its chunks (`expand_marks`'s walk), or only evict on a pool `verify`/scrub
  has vouched for — and say the per-delete cost in `release_blob`.

### F10 — The C4 run status gives two answers for `test app` (medium)

- Where: `docs/timeline.md:296-297` ("`test e2e` and `test app` are; a full
  `test fed` run is owed") vs `docs/family_cutover.md:59` ("`test e2e` is green
  on the merged tree; `test fed` and `test app` are owed a full run"). The only
  dated e2e record is `docs/testing.md:102`'s green of 2026-09-11, before the
  deletions landed.
- What: one of the two is wrong, and neither carries a date for a run after
  `c9129b9b`. `family_cutover.md:479-480` gates the wave on all three lanes
  "once"; `test fed`'s owed entry (`family_directory.md:623-627`) is the honest
  model.
- Fix: pick one truth, date it, and have the other doc point at it.

### F11 — The services banner still says S0–S2 (medium)

- Where: `docs/family_services.md:11-14` ("the bytes half's S0–S2 built … the
  disk-pressure trim and kurji's `fold_over` owed") against its own kurji
  section `:399-401` ("S3 built 2026-09-12 but for the trim") and
  `docs/timeline.md:187-190` ("S0–S3 … a delete evicting a pool-backed store
  copy").
- What: the eviction landed in `5a494bb2`. A reader who stops at the banner is
  told S3 is not built — the same drift F1 was, with the number this time. The
  owed half is right.
- Fix: restate as "S0–S3 built — … a delete may evict a pool-backed copy;
  the disk-pressure trim and `fold_over` owed".

### F12 — The timeline's "still open" list names the slices that just landed (medium)

- Where: `docs/timeline.md:222-226` ("G8's slices: the restore-drill
  notification, the safety screen's proof, the Takeout shape cell, the webview
  lanes, the voice audit") against `:305-309` ("Landed so far (2026-09-12): the
  restore-drill notification … the safety screen's test … the takeout shape
  cell"). `:195` ("notably 16's restore-drill row") and `:306` ("`f2f17506`-era
  pulse") are the same drift.
- What: `1d2c0341`/`f906aa7d`/`2851b37e` landed those three; the "gaps that
  still cost" paragraph and the pendings pointer were not updated, and the
  attribution names the undo commit rather than the drill commit.
- Fix: restate both summaries (three lands + webview lanes/voice audit), point
  the pendings note at promise 16's phone-join, credit `1d2c0341`.

### F13 — `verdict.js`'s copy has a live twin, and the twin's dot disagrees (low)

- Where: `web/apps/vreji/verdict.js:16-33` (`dot_of`'s rule, `UNKNOWN`) vs
  `web/apps/talebox/Safety.svelte:32` (`tone` rebuilt), `:41-47` (the same two
  sentences hard-coded), `:56` (`tone[safety.state]`).
- What: the extraction gave the copy one owner and left the home island's strip
  holding the old map — including a plain `.dot` (green) for the "can't tell"
  state where the new rule says hollow. One verdict, two renderings, only one
  tested.
- Fix: have `Safety.svelte` read the same module — move `verdict.js` under
  `web/common/` (two islands read it) and use `dot_of`/`UNKNOWN` there.

### F14 — The push cache takes the write lock on every ask (low)

- Where: `common/src/push.rs:177-181` (`CACHE.wlock()` before the stat).
- What: the fix is right in what it buys — a write is seen in the same second —
  but the freshness needs only a stat, and every `registrations()` (every
  addressed ping's `resolve`) now serializes on the write lock and holds it
  across `fs::metadata`/`fs::read`. The old read-lock fast path is gone even
  when the mtime has not moved.
- Fix: stat first, compare under a read lock, and take the write lock only
  when the mtime moved.

### F15 — `tests/it` is 211 in the docs, 212 in the tree (low)

- Where: `docs/testing.md:45` and `:110`; the new cell is
  `slepau/talebox/tests/it/takeout.rs:104`.
- What: 207 `#[test]` + 6 `#[tokio::test]` minus one doc-comment mention = 212
  functions at HEAD (211 at `88f0819f`, so pass 1's F7 fix was exact then). The
  takeout cell moved it.
- Fix: bump to 212 next touch.

### F16 — `media_missing`'s second column changed meaning silently (low)

- Where: `common/src/vreji.rs:444` ("recorded blobs checked, **missing**,
  seconds") vs `slepau/kurji/src/db/blobs.rs:457-461,512-516` (the row now
  counts the *lost*, after pool-backed absences are spared).
- What: the one table that documents rows still reads "missing", which now
  means "nobody can bring it back" — the opposite reading for an evicted copy.
  `blobs.rs`'s own doc says "lost"; the table is what other readers trust.
- Fix: say `missing (nobody can re-materialize)` — one parenthetical.

### F17 — Promise 11 says "the only redirect" (low)

- Where: `docs/promises.toml:205` vs `slepau/talebox/src/web/door.rs:146-177`
  (root redirects, the app bounce, the trailing-slash `301`) and
  `slepau/talebox/src/web.rs:47-51` ("the only redirect **to another box**").
- What: local `307`/`301`s remain and must; the promise's `says` drops the
  qualifier, so the claim as written is checkable and false.
- Fix: "with blob 307s the only cross-box redirect".

### F18 — The undo asks one holder where a read can answer from any (low)

- Where: `slepau/kurji/src/canon.rs:449-475` (`bytes_reachable` takes
  `get_by_hash`'s single row) vs `def.rs:1297-1330` (`evictable` walks **every**
  holder for exactly this reason).
- What: a twin with no pool address makes an undo refuse a re-link that a read
  of the *other* twin would have served. Refusing is the safe direction, but
  the doc-comment says "the same decision a read makes", and it is one row's
  decision.
- Fix: ask the all-holders question `evictable` asks, or say the single-row
  choice is deliberate.

### F19 — The drill tick opens the same log twice (low)

- Where: `slepau/vreji/src/pulse.rs:260-265` (`safety::screen(&log, now)`) then
  `:280-283` (`open_at(log)` again in `drill_due`).
- What: `safety::read` already takes a `DatabaseReader` (`safety.rs:274`), so
  the tick pays a second open for no new information; worse, a failure of that
  second open silently drops the safety verdict for the tick too (`verdict`'s
  `?`).
- Fix: open once in `verdict`, then `safety::read` and the drill row on that
  handle.

## LOC

- Window (`88f0819f..HEAD`): 61 files, +2064/−1078. Added lines by path: Rust
  production 1164, Rust test 273 (≈4.3:1), web code 125, web test 346, docs
  132, manifests/config 24. Test-heavy where it should be — the extraction and
  the shape cell — and docs carry the restatements.
- Repo (tracked, `wc -l`): Rust 248,490 production / 55,549 test ≈ 4.47:1;
  JS/MJS/Svelte 59,453 / 15,162 ≈ 3.92:1.
- Method: path classification as pass 1 (`*/tests/*`, `*tests.rs`, `test.rs`,
  `test_env.rs`, `fixture*`, `*.test.js`); inline `#[cfg(test)]` and
  `src/web/tests_dialed.rs` count as production, the steady convention.

## Verdict

The code half of this window is the strongest it has been: F4 closed the
duplication it was asked to, the eviction tests are real, and the drill arm's
state machine is right on the first read. What costs money now is F8 — the
yearly drill's evidence depends on which binary a person happens to type — and
F9, one stat standing in for a restore decision that deletes the last copy.
The rest are status lines that have already drifted once (F10–F12) and small
seams worth a next-touch pass. No highs; nothing here wants a rewrite.
