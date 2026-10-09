# Tests and leftover mechanics — a read-only audit

Worktree fork of `master` at `1b092d4b`. No tracked file was changed and
nothing was built, run or started. Every number below comes from the tree
with `git ls-files`, `rg`, `wc` and one throwaway `python3 - <<PY` pipeline
(no file written). Where a claim needs a running thing, it says so.

Two sibling changes are deliberately out of scope (per the brief): the
savefile lane's deletion (`common/src/cache.rs`, `common::init::backup::{…}`,
`save_db`, `Cache`, `CACHE_PATH`) and the home-relative path redesign
(`TALEBOX_DATA` + derived names, every per-path env retired). Nothing below
audits those, and nothing below reports path-env duplication.

---

## 0. How the numbers were made

```sh
git ls-files                                   # the file list (tracked only)
rg -c '^\s*#\[test\]'      <pkg>               # plain unit tests
rg -c '^\s*#\[tokio::test' <pkg>               # async unit tests
wc -l                                          # lines per file
```

The census pipeline, stated once, so it can be re-run:

- **source lines** = lines in `.rs` files that are not test files, minus the
  spans inside their own `#[cfg(test)] … { … }` blocks (brace-matched from
  the `#[cfg(test)]` line).
- **inline test lines** = whole files that are test modules — anything under a
  `tests/` directory inside `src/`, anything named `tests.rs` / `tests_*.rs` /
  `*_tests.rs`, and anything a source file reaches through
  `#[cfg(test)] mod NAME;` — **plus** the brace-matched `#[cfg(test)]` blocks
  left in the source files. This matters: a crate like `pool` keeps its tests
  in `src/tests.rs`, `src/tests_place.rs`, `src/tests_exit.rs`,
  `src/tests_release.rs`, `src/tests_escrow.rs`, pulled in by
  `#[cfg(test)] mod tests;` — a census that only greps for `mod tests {`
  **undercounts pool by ~8.2k lines**.
- **tests/ dir lines** = the crate's *top-level* `tests/` directory only
  (`<pkg>/tests/**`). For talebox that is `tests/it/`, 23 114 lines.
- **test count** = `#\[test\]` + `#\[tokio::test\]` occurrences (functions,
  not assertions).

Runners (`scripts/test.nu`): every Rust package runs through
`cargo nextest run -p <pkg> [--features …]` plus `cargo test -p <pkg> --doc`
(`test unit <pkg>`); nextest's own profile is `.config/nextest.toml`
(one process per test, `num-cpus` threads capped at 128, a 4-wide `matrix`
group, 180 s hard clock). `samn` gets `--features radio` automatically —
without it the lane would go green over zero tests. JS runs under
`node --test` (`web/package.json`'s `test`, one process per file via
`test.nu`'s `node_tests`); `web/lint_islands.test.js` is a source-lint
suite on the same runner. The stack lanes are `test e2e` (nginx + auth,
chunk, kurji, tavla + `client_headless`), `test app` (the Tauri headless
shell + `tcima` weather shim), `test fed` (two boxes), `test matrix`
(floor A in-process cells + `--soak`), `test bench` (tavla's `bench`
feature), `test drill` (dacru ingest).

---

## 1. LOC census

| package | source | inline test | `tests/` dir | total | #`#[test]` | #`#[tokio::test]` | % test | runner | verdict |
|---|---:|---:|---:|---:|---:|---:|---:|---|---|
| `common` | 22 579 | 10 599 | 227 | 33 405 | 340 | 23 | 32.4 % | `test unit common` | earns it — the shared floor (`spine`, `conf`, `knobs`, `household`); the 227 `tests/` lines are `pool_backup.rs`, which the savefile sibling is already removing |
| `pool` | 11 999 | 8 238 | 0 | 20 237 | 163 | 0 | 40.7 % | `test unit pool` | earns it — this crate's tests **are** the seal/GC/escrow/release contract; a byte change here is unrecoverable, so the density is the point |
| `client` | 19 096 | 10 351 | 0 | 29 447 | 248 | 46 | 35.2 % | `test unit client` | earns most of it; ~370 lines are the reach-cache the client never feeds (below) |
| `dacru` | 36 026 | 14 298 | 0 | 50 324 | 404 | 1 | 28.4 % | `test unit dacru` | earns it — every room/kind/quirk of the FUSE door pinned in-module; the biggest single unit suite after kurji |
| `notci` | 1 298 | 499 | 0 | 1 797 | 15 | 0 | 27.8 % | `test unit notci` | earns it — the note grammar, small and exact |
| `smuni` | 4 828 | 1 666 | 243 | 6 737 | 70 | 0 | 28.3 % | `test unit smuni` (+`goldens.rs`) | earns it; `tests/goldens.rs` is the frozen-table witness |
| `tcima` | 694 | 0 | 249 | 943 | 1 | 6 | 26.4 % | `test unit tcima` | earns it — whole suite is `tests/weather.rs`, the shim's own behaviour |
| `samn-common` (submodule) | ~4 800 | 0 | 0 | ~4 807 | 11 | 0 | ~0 % | built behind `radio` only | thin-but-adequate — drivers + register maps; not in the root workspace |
| `app` (own workspace) | 10 351 | 2 620 | 0 | 12 971 | 106 | 3 | 20.2 % | `test unit` inside `app/` + `test app` | earns it — the shell's journal/offline rules |
| `slepau/auth` | 15 293 | 9 667 | 0 | 24 960 | 136 | 62 | 38.7 % | `test unit auth` | earns it — sessions, revocations, the knobs door, the spine |
| `slepau/chunk` | 13 373 | 7 738 | 0 | 21 111 | 165 | 16 | 36.7 % | `test unit chunk` | earns it — note history/trash/graph |
| `slepau/kurji` | 61 252 | 31 890 | 0 | 93 142 | 453 | 168 | 34.2 % | `test unit kurji` | earns it — the largest unit suite in the tree (621 tests) over the largest service; the media pipeline cannot be tested from outside |
| `slepau/lanli` | 28 205 | 14 430 | 0 | 42 635 | 235 | 61 | 33.8 % | `test unit lanli` | earns it — the librarian's ladder, sweeps, judgments and vector sidecar |
| `slepau/lasna` | 1 715 | 703 | 0 | 2 418 | 13 | 8 | 29.1 % | `test unit lasna` | earns it; `src/tests/tls.rs` (537 lines) is the whole tunnel's proof — and lasna is dormant, so it is also the only proof |
| `slepau/progra` | 2 903 | 1 087 | 0 | 3 990 | 23 | 2 | 27.2 % | `test unit progra` | earns it |
| `slepau/samn` | 3 284 | 753 | 0 | 4 037 | 22 | 1 | 18.7 % | `test unit samn` (**auto** `--features radio`) | earns it — the off-build runs zero tests, so `radio` is the only honest lane |
| `slepau/talebox` | 18 129 | 15 546 | 23 114 | 56 789 | 391 | 173 | **68.1 %** | `test unit talebox` + `cargo test --test it` (one binary) | **the number to have an opinion about**: two-thirds of it is tests, and 23 114 lines are `tests/it/` alone. Mostly earned (below) — but the harness is where it spends |
| `slepau/tavla` | 27 625 | 16 007 | 0 | 43 632 | 300 | 75 | 36.7 % | `test unit tavla` (+`test bench`) | earns it — conversations, the tool loop, the wire |
| `slepau/vreji` | 5 946 | 2 459 | 0 | 8 405 | 68 | 18 | 29.3 % | `test unit vreji` | earns it |
| `slepau/zarci` | 2 574 | 1 039 | 0 | 3 613 | 24 | 2 | 28.8 % | `test unit zarci` | earns it |
| **Rust total** | **287 170** | **149 590** | **23 833** | **460 593** | **3 177** | **665** | **37.7 %** | | |

Test functions, Rust: **3 842**. Ignored (`#[ignore]`): **25**, every one a
lane or an evidence input (`kurji`'s corpus, the matrix soak, smuni's
goldens).

### The JS side

| group | files | lines | `test(…)` cases | `assert.*` | runner | verdict |
|---|---:|---:|---:|---:|---|---|
| `web/apps/**` | 102 | 26 181 | 1 236 | 5 369 | `node --test` | earns it — one file per store/view module, ~4 asserts a case |
| `web/common/**` | 33 | 6 487 | 309 | 1 059 | `node --test` | earns it — the shared stores/utils |
| `web/e2e/**` | 11 | 3 913 | 45 | 310 | `test e2e` / `test app` | earns it — real nginx, real services, the door *killed mid-scenario* |
| `web/lint_islands.test.js` | 1 | 182 | 15 | 40 | `node --test` | earns it — the `app_href`/island lint is a build gate, not a test |
| `app/src/*.test.js` | 3 | 1 091 | 35 | 137 | `test app` (node) | earns it |
| web non-test JS+Svelte | — | 81 558 | — | — | — | the denominator |
| **JS total (tests)** | **150** | **37 854** | **1 640** | **6 915** | | |

### The harness-to-assertion ratio (the glaring ones)

`slepau/talebox/tests/it/` is one binary (23 114 lines, 246 test functions,
**1 507** `assert` occurrences — ~6.1 assertions per test, ~94 lines per
test). The scaffolding split:

| file | lines | asserts | tests | ratio |
|---|---:|---:|---:|---|
| `node/mod.rs` (the pty/process harness) | 1 175 | 15 | 1 | **78 lines per assert** |
| `node/api.rs` (the vocabulary the suites assert in) | 220 | 12 | 0 | a helper, no tests of its own |
| `main.rs` (module list + the one-binary rationale) | 83 | 0 | 0 | pure scaffolding |
| `tmp/mod.rs` (TMPDIR wrapper) | 42 | 0 | 0 | pure scaffolding |
| `audit.rs` (a file reader for the audit suites) | 60 | 0 | 0 | pure scaffolding |
| `dacru.rs` (locates the built binary) | 73 | 2 | 0 | pure scaffolding |
| **harness subtotal** | **1 653** | **29** | **1** | **7 % of `it/`** |

So the harness is 1 653 lines (7 %) and the *best* ratio in the tree for a
scaffolding file is 78 lines of harness per assertion. That is not a defect
by itself — `node/mod.rs` boots real processes and allocates a pty, and every
suite above it benefits — but it is the honest measure of what the suite
costs before a single assertion is written. The suites themselves:

| suite | lines | asserts | tests | lines/test |
|---|---:|---:|---:|---:|
| `release.rs` | 1 218 | 132 | 9 | 135 |
| `anchor_blind_filing.rs` | 1 976 | 74 | 17 | 116 |
| `config_audit.rs` | 1 382 | 60 | 21 | 66 |
| `tavla_blind.rs` | 1 687 | 105 | 22 | 77 |
| `anchor_blind_ingest.rs` | 1 545 | 127 | 25 | 62 |
| `anchor_blind_views.rs` | 1 541 | 107 | 19 | 81 |
| `anchor_blind_progra.rs` | 1 383 | 86 | 13 | 106 |
| `join_ceremony.rs` | 905 | 91 | 13 | 70 |
| `lanli.rs` | 1 309 | 78 | 6 | 218 |
| `ingest.rs` | 929 | 72 | 5 | 186 |
| `mount_world.rs` | 809 | 53 | 6 | 135 |
| `one_binary.rs` | 494 | 52 | 4 | 124 |

The `anchor_blind_*`/`tavla_blind` family is 8 132 lines of the 23 114
(35 %), written *from the docs and the harness alone, never from the
implementation* (the "blind rule"). Five suites, 96 cells, 499 assertions.
**They earn every line**: a red cell there is a finding, not a broken test,
and the harness they share is exactly why they can be authored blind. The
scaffolding is large because each cell is a full ceremony (register, join,
publish, dial), not because the assertions are thin.

`common`-side helpers worth naming: `common/src/test_env.rs` is the one
landed `TmpDir` (the harness's `tmp/mod.rs` is a 42-line wrapper over it, and
`common/src/init/mod.rs`'s test module re-implements a `tmp_dir` in 1 line) —
consolidated, not duplicated. The `#[cfg(test)]` helpers in `common/src/*`
are in-module, not separate "crypto-style" helper crates; measured as inline
test lines above.

Verdicts, one line each:

- `common`, `pool`, `client`, `dacru`, `notci`, `smuni`, `tcima`, `auth`,
  `chunk`, `kurji`, `lanli`, `lasna`, `progra`, `samn`, `tavla`, `vreji`,
  `zarci`, `app`: **earn their lines** — each is a service's own contract,
  and there is no cheaper cell that would catch a regression the same way.
- `pool`, `kurji`, `lanli`, `tavla`: **earn a lot of lines** — the highest
  absolute test mass in the tree, and the highest consequence per byte sealed
  or row written.
- `slepau/talebox/it`: **earns most of it**, thin in two places: the reach-card
  door's tests (below) exercise a mechanic nothing wires, and the
  `nowhere_to_ask` path is asserted nowhere.

---

## 2. Outdated mechanics

Each entry: `path:line` evidence, how absence was established, lines that
die, what breaks.

### 2.1 The reach-card door and the client's reach cache — the biggest one

**Server half** — `slepau/talebox/src/directory.rs`. The route block itself
says so at `directory.rs:891`: *"**Nothing PUTs one and nothing GETs one
today**: no client calls these routes — cards travel by wire beacon instead
(`Node::beacon`/`Node::heard`, the box's own card cache) — and only this
file's tests drive them."*

- `GET`/`PUT /f/{key}/at` route — `directory.rs:900-912` (with its comment
  `888-899`), endpoints `get_at_endpoint` `991-1008`, `put_at_endpoint`
  `1010-1035`.
- `Directory::cards` `413-455`, `Directory::put_card` `456-509`,
  `enum CardPut` `206-218`, `stored_card` `688-713`, `write_card` `756-763`,
  `card_dir` `785-789`, `card_path` `790-795`, `prune_cards` `714-743`,
  `card_response` `1258-1262`, and the `prune_cards` call at `405` inside
  `put()`.
- Tests that drive them: `directory.rs:2001-2234` (helpers `card_of`,
  `card_body`, `at_path`, `at_path_of` and five `#[tokio::test]`s; four are
  card-only, one is the index test that sits between them).

Established by: `rg -n 'put_card|\.cards\('` across the tree — the only
callers are `get_at_endpoint`/`put_at_endpoint`, and those are mounted only by
`routes()`; `rg 'ReachCache|put_card' ` finds no other crate. The
`create`-style signed byte does **not** change: `SignedReach`/`ReachCard`
(`common/src/reach.rs`) stay, because beacons carry them
(`slepau/talebox/src/fed/node.rs`, `transport.rs`).

**Client half** — `client/src/family/reach.rs` (186 lines). `ReachCache`
(`reach.rs:32-112`: `open`, `get`, `accept`, `persist`) is opened in
production (`family/mod.rs:486`, `:558`) and read by the dial plan
(`family/mod.rs:536` → `reach::roads`), but its only writer, `accept`
(`reach.rs:73-85`), has **test-only callers**: `rg -n '\.accept\('`
→ `family/mod.rs:669` (inside the `#[cfg(test)]` `a_cell` helper) and
`family/tests.rs`. So in production the cache file is always empty and
`roads`'s card branch never fires. `reach::names` (`reach.rs:152-155`) has
**no caller at all**. The doc at `reach.rs:79-85` admits it: *"Only
`#[cfg(test)]` callers offer a card in today … the NAT'd household's repair,
still owed."*

- `client/src/family/reach.rs`: struct+impl `32-112`, `names` `152-155`,
  `key_from_hex` `156-162`, `CardError` `163-186` — ~112 lines; `roads`
  (`113-153`) stays but loses its `cache` parameter and card branch (~12
  lines).
- `client/src/family/store.rs:173` `reach_path` (~6 lines), and the
  `reach.json` layout test `family/tests.rs:775`.
- `client/src/family/mod.rs`: the `cards: ReachCache` field `445`, `open`
  `486`, the repair reassign `558`, the `roads(…&inner.cards…)` call `536`,
  the test-only card seeding `666-680`.
- Tests: `family/tests.rs:581-763` (7 card/roads tests, ~183 lines),
  `:883` (`CardError::NotInRecord` display), `slepau/talebox/src/fed/tests/conn_driver.rs:1257`.

Total: **~500 lines server + ~370 lines client ≈ 870 lines.**

**What breaks if it goes.** Two real interfaces, and they are *landed*, not
sketched:
- the `/f/{key}/at` HTTP routes. `docs/family_directory.md` lists them as
  built (`:32-33`), describes them at `:125-128` ("The directory can carry one
  too… the road back for a phone that never beacons"), and calls the GET
  "available if repair wants cards — optional" (`:211`). The module doc at
  `directory.rs:8-18` describes four routes. Removing them shrinks a
  documented public surface; nothing dials it.
- the on-disk card layout `<root>.at/<box>.json` (`card_dir`/`card_path`) and
  the client's `reach.json` — file formats nothing writes in production.

No signed byte, no record format, no pool address changes. What is missing is
not the *mechanism* but the *caller*: a box publishing its own card under the
family key, and a peer's matching GET. The directory doc deliberately calls
that optional, so deleting the endpoints is a decision about W4, not a
cleanup of dead code.

### 2.2 `common::init`'s whole-DB JSON recovery ladder

`common/src/init/mod.rs`:

- `pub async fn init` `60-88` (doc 60-85 + fn), `fn init_at` `90-123`,
  `fn pool_head` `137-155`, `fn refuse_torn` `194-205`. All four die:
  `init_at` and `pool_head` and `refuse_torn` are private and used **only**
  by `init`; `init`'s only caller in the whole tree is
  `common/tests/pool_backup.rs:221` — a test. Every service boots through
  `common::spine::boot::ladder` instead, which has its own `ladder_at*` tests
  (`spine/boot.rs:68`, `:171`) and shares only `read_db` + `pool_head_bytes`
  (`init/mod.rs:126`, `:170`) — those **stay**, `boot.rs:90`/`:115` use them.
- Ladder tests that exist only for the dead path: `init/mod.rs:365-496`
  (`the_db_file_stays_authoritative`, `the_pool_head_recovers_a_deleted_db`,
  `a_corrupt_db_file_falls_through_to_the_pool`,
  `nothing_anywhere_is_an_empty_db`,
  `a_verified_head_that_doesnt_parse_refuses_to_boot_rather_than_starting_empty`,
  `a_snapshot_from_the_future_refuses_to_boot`) — ~132 lines, duplicated by
  `spine/boot.rs`'s own ladder tests.

Total: **~95 code + ~132 test lines ≈ 225.**

Established by: `rg -n 'init::init|init_at|pool_head'` across `*.rs`. One
`pub` item (`init`), so a library other crates *could* call — and none does.

**What breaks if it goes.** Nothing on the wire or on disk. But note the
coordination: `common/tests/pool_backup.rs` is the savefile lane's test
(`save_db`, `Cache`, `backup_service`) and the savefile sibling is already
deleting that lane, so `init`'s last caller disappears in the same change.
This is the one place my audit leans on a sibling's change; deleting `init`
alone would strand `pool_backup.rs`.

### 2.3 `slepau/vreji/src/db/mod.rs::path` / `boot`

`path` `56-62`, `boot` `95-104`. `boot` calls `path`; **nothing outside the
module calls either**: `rg -n 'db::boot|db::path|vreji::db'` over the tree
returns zero hits. The running box does not write its log onto this spine
(the module doc at `db/mod.rs:19-24` says so), so only `boot_at` +
`materialize` are reachable — `boot_at` has a caller in the module's own test
(`:205`).

Total **17 lines.** What breaks: nothing; `boot`/`path` are the pair that
would place the spine "beside `DB_PATH_LOG`" only if a box ran it, and none
does. Keep `boot_at`/`materialize`/`path` only if the restore path is meant
to grow a CLI entry point; today only `boot`/`path` are unreachable.

### 2.4 `commands::write` / `commands::request` / `commands::cached`

`app/src-tauri/src/commands.rs:191-200`, `:210-213`, `:224-229` — three
`#[tauri::command]`s registered in the invoke handler
(`app/src-tauri/src/lib.rs:128-131`) that **no JS invokes**:
`rg -o 'invoke\("[a-z_]+"'` over `app/` and `web/` lists 14 command names and
none of these three. The bridge uses `socket_send` (which shares the same
`queue`/`read` helpers — those also stay for `socket_send`, `commands.rs:133`
and `:141`), `pending`, `http_fetch`, `download`, and the family/log/scan
family. `Shell::cached` (`core/mod.rs:469`) is **not** dead — it has many
production callers (`http.rs:245`, `notify.rs:610`, `core/mod.rs:534`,
`:716`, …) — only the *command* wrapper that exposes it to the webview has no
caller.

Total **~20 lines + 3 handler lines = 23.** What breaks: nothing (a command
that was never on the ACL's webview side); `write`'s doc even says
"`socket_send` is the path the SPAs take; this one exists for anything that
knows it is journaling" — nothing does.

### 2.5 `Pool::snapshot_with`

`pool/src/lib.rs:1149-1162` (doc + fn). Established by
`rg -n '\.snapshot_with\('`: every caller is under `#[cfg(test)]` —
`common/src/spine/boot.rs:384/438/464`, `slepau/{auth,chunk,kurji,progra}/
src/db/spine.rs` test modules, `zarci/src/store/spine.rs:730/756` (also
inside the file's `#[cfg(test)]` at `:522`), `pool/src/tests.rs:798/1339`.
The two production lanes call `snapshot_reader_with`
(`common/src/init/backup.rs:631`) and the buffered `snapshot` (`pool/src/cli.rs:504`,
`pool/src/escrow.rs:599`, `slepau/auth/src/knobs.rs:296`). `snapshot` and
`snapshot_reader` **stay**; only the `Applied`-carrying buffered twin with no
production caller dies.

Total **14 lines.** What breaks: nothing on the wire (the head a test mints
is byte-identical to the streaming path's, per the doc at
`pool/src/lib.rs:1198-1201`). Tests that seal with it can move to
`snapshot_at`/`snapshot_reader_with`.

### 2.6 Docs and copy that lie

- `config/knobs.toml:47-51` — the kind list names `retention` as a kind "the
  door's rather than the page's… the pool's own grammar". `common::knobs::Kind`
  (`common/src/knobs.rs:80-121`) has **no `Retention` variant**, no knob row
  wears it, and `rg -n retention --glob '*.toml'` finds it only in this
  sentence. The sentence describes a kind the code cannot parse — a setting a
  reader would hunt for. Delete the phrase (and the `secret` half if 2.7 goes).
  ~3 lines.
- `docs/ui/plan.md:691-692` — the C6 line pins "the offline notes list is
  imported but unrouted — `web/apps/chunk/pages/Well.svelte`", but
  `Well.svelte`'s imports (`web/apps/chunk/pages/Well.svelte:2-14`) contain
  no `Notes`; `Notes.svelte` is routed under Views today (`atlas.md`, chunk
  `Views → pages/Notes.svelte`). And the "Fixed since: T2, S1–S3, V1,
  E1–E2, P1–P2" line cites ids (`E1`, `E2`, `P1`, `P2`, `S1–S3`, `V1`) that
  appear **nowhere else** in the doc — the audits that defined them were
  deleted and the ids were never re-homed. ~2 lines, plus the dangling-id
  cleanup.
- `scripts/test.nu:74` — names `.mush/scratch/app_lane.log` as run evidence;
  `.mush/**` is a harness worktree artifact not visible from a worktree and
  not a path this repo produces. Rewrite the sentence without the path. ~1
  line.
- `AGENTS.md:34` — the `slepau/` row says talebox "owns the CLI (`doc`,
  `spine`, `status`, the exit hatch)". The real subcommands
  (`slepau/talebox/src/main.rs:40-67`) are `doc`, `checkout`, `status`,
  `spine`, `settings`, and `pool` flattened (which carries the exit hatch).
  Two real subcommands are unlisted. ~1 line.
- `docs/readme.md:90-147` — the "Folded and deleted" table records only the
  2026-09-26 and 2026-09-21 sweeps. `git log --diff-filter=D -- docs/*.md`
  shows four earlier sweeps it omits: 2026-09-16 (`docs/tales/*`), 2026-09-11
  (`dacru_restructure`, `issues_2026-08-28`, `lanli_now`,
  `review_phase7_2026-09-08`), the 2026-09-04/03/02 tales deletions, and
  2026-08-26 (`app_audit`, `app_platform`, `pool_audit`, `routing_plan`,
  `talebox_consolidation`, `talebox_diagrams`, `talebox_mvp`). The section's
  own promise is "named here so an old citation is not a dead end" — for
  those, it is one. ~10 lines if re-tabled.
- `slepau/talebox/src/first_boot.rs:339-365` — `nowhere_to_ask`'s doc says it
  prints "`docs/family_client.md`'s sentence", but the printed copy is a
  drifted second half: the canonical sentence
  (`client/src/family/mod.rs:598-602`, `docs/family_client.md:63-65` and
  `docs/family_directory.md:135`, which `join::nowhere()` itself returns) is
  *"…Ask your admin for the invite link, or the box's address."* while
  `first_boot.rs:364` prints *"Ask for an invite with an address, or re-run
  once the directory is up."* Two spellings of one fact that the module
  comment claims is one. ~2 lines (print the canonical sentence, or fix the
  claim).

### 2.7 Borderline: `Kind::Secret`

`common/src/knobs.rs:99-107` (variant), `:124` (`is_secret`), `:450-451`
(`holds`), `:395` (`coerce`'s fallthrough) — and its three production readers
(`slepau/talebox/src/settings.rs:103`, `slepau/auth/src/knobs.rs:261`, `:397`,
`auth/src/db/spine.rs:1007`). The knobs.toml header says *"no row wears it any
more"* and a test pins that (`slepau/auth/src/knobs/tests.rs:155` asserts no
knob is `Secret`). So the write-only branch is never taken at runtime — a
mechanism with no user. **I would keep it** (see §4): it is the door's
promise, it has live callers, and removing it would let a future
`kind = "secret"` row leak its value. It is the honest "no row wears it", not
dead code.

### 2.8 `.gitignore` rows for bare-relative paths

`/db.json` (`.gitignore:24`), `/cache.json` (`:25`), `/db_pool` (`:28`) and
its unanchored duplicate `db_pool/` (`:55`), `pocket/` (`:31`), `media_/`
(`:17`) — each exists for a bare-relative default that still exists at
`HEAD`: `Conf::new`'s `db.json`/`cache.json` (`common/src/conf.rs:303`,
`:309`), `POOL_FOLDER`'s `<dataset>_pool` (`common/src/utils.rs:176-178`,
`:270-271`), `POCKET_DIR`'s `"pocket"` (`common/src/gossip.rs:86-87`),
`MEDIA_FOLDER`'s `"media_"` (`slepau/kurji/src/lib.rs:29-30`). The comment at
`.gitignore:23` even names `common/src/utils.rs` as the source.

**This is the one entry I am not sure about**, because the home-relative
redesign (sibling b) replaces all four bare defaults with `TALEBOX_DATA`-
derived paths. At `HEAD` these rows have live writers (a service run from the
repo root with no env); after that redesign they catch nothing and should go
with the defaults. I flag them as `per-sibling-b`, not as standalone kruft.
~12 lines including their comments.

---

## 3. Ranked "phase out" list

| # | item | lines removed | cost of going |
|---|---|---:|---|
| 1 | reach-card door + client `ReachCache` (2.1) | **~870** | loses two landed-but-unwired routes (`/f/{key}/at`) and two inert file layouts; forecloses the optional W4 repair |
| 2 | `common::init` whole-DB ladder (2.2) | **~225** | none; needs the savefile sibling to land first (`pool_backup.rs` is its last caller) |
| 3 | docs/copy fixes (2.6) | **~20** | none — prose and one printed sentence |
| 4 | `commands::write`/`request`/`cached` (2.4) | **~23** | none |
| 5 | `vreji::db::path`/`boot` (2.3) | **~17** | none |
| 6 | `Pool::snapshot_with` (2.5) | **~14** | none on the wire; retarget the tests that seal with it |
| 7 | `.gitignore` bare-path rows (2.8) | **~12** | only correct *after* the home-relative redesign lands |
| | **total** | **~1 180** | of which **~1 100** is code/tests and ~90 is docs/copy |

Ordered by consequence-of-removal *descending*, not by size: (2) and (3) are
free and should go first; (1) is the biggest but the only one that forecloses
a planned feature, so it wants the owner's explicit "W4 is dead" rather than
an agent's inference.

---

## 4. Keep, and here's why

- **`node/mod.rs` + `node/api.rs` (1 653 harness lines).** The blind suites
  are authored from the docs and the harness alone; the harness is the reason
  that is possible, and it is shared by all 246 tests in the one binary. The
  78-lines-per-assert ratio is the price of a real pty and real processes.
- **`Kind::Secret` + `is_secret()`** (2.7). No row wears it, but it is the
  write-only promise and three shipped readers implement it. Deleting it
  would be a net loss: a future `secret` row's value could then be read back.
- **`anchor_blind_*` / `tavla_blind` (8 132 lines).** Five blind suites, 96
  cells. A red cell is a finding, not a broken test. Worth every line.
- **`CHUNK_PAGE_PATH` + `slepau/chunk/build.rs` (`config/names.toml:581`).**
  Nothing in the repo sets it (the row's `about` says so honestly), but it is
  the documented cross-compile hatch — the same shape as `WEB_DIST_EMBED` —
  and it is read by a real build script. A knob whose setter is absent is not
  the same as a knob whose reader is gone.
- **`samn`'s `radio` feature.** The off-build ships nothing (a family node
  has no antenna) and buys a workspace whose bare `cargo build` skips the
  whole SPI/gpio subtree. `test unit samn` names the feature for exactly this
  reason; keeping it is what makes the off-build *honest* rather than silent.
- **`config/names.toml` as a whole.** All 109 rows have a real, non-comment
  read in shipped code (checked row by row). The one that looked stale —
  `CHUNK_PAGE_PATH` — is the build-script hatch above. Nothing to delete here.
- **`container/talebox.dockerfile` (32 lines).** Read only by prose
  (`readme.md:138,206`, `AGENTS.md:48`) and built by no script — there is no
  CI in the tree. It is a reader-facing artifact, not a mechanic with a
  caller, so it is a judgement call: I would keep it (it costs 32 lines and
  documents the image) but a "delete anything nothing runs" rule would take
  it.
- **`pool/TO_FIX.md`, `app/TO_FIX.md`, `slepau/lasna/TO_FIX.md`.** These read
  like stale lists but are live ledgers: every open item is explicitly
  device- or network-gated, and the closed ones are struck through with the
  commit. Not kruft.

---

## 5. Looked at, clean

- **`notci/`** — 3 source files, linked by `common`, `client` and `dacru`
  (`common/Cargo.toml:13`, `client/Cargo.toml:15`, `dacru/Cargo.toml:19`).
  Read.
- **`smuni/`, `tcima/`** — real workspace members with real consumers
  (`slepau/kurji`, `slepau/lanli`, the `--weather` lane). Read.
- **`samn-common/`** (submodule) — 4 807 lines, 11 tests, present and read
  behind `radio`.
- **`keys/`** — gitignored (`**/keys/**`), zero tracked files; the "helpers"
  are defaults (`K_PUBLIC`/`K_SECRET` = `keys/public.k`/`keys/secret.k`) with
  real readers in every service's boot.
- **Dead doc citations** — a tree-wide scan of every `docs/*.md` reference
  found no citation to a missing doc; the four apparent hits
  (`docs/2024/notes.md`, `docs/deep/note.md`, `docs/notes/todo.md`,
  `docs/todo.md`) are fixture paths inside tests
  (`mount_tree.rs:253`, `adopt.rs:121`, `ingest.rs:3399`), not citations.
- **`config/names.toml` (109 rows)** and **`config/knobs.toml`** — audited by
  `slepau/talebox/tests/it/config_audit.rs` in both directions; every declared
  name has a reader and every read name is declared or in
  `NOT_CONFIGURATION` (31 entries, each with a reason and each pinned live).
- **`.config/nextest.toml`** — the one runner profile, with the `matrix`
  group actually filtering `fed::tests::matrix::`.
- **`app/src-tauri/src/core/family.rs:82`** `#[allow(dead_code)] secret` —
  the field must stay: `deny_unknown_fields` would refuse a blob that carries
  `secret` if the field were dropped.
- **`kind.is_secret()`'s three call sites** — live and load-bearing (2.7).
- **`Roads`/`names`/`CardError`** — only `names` and the client `CardError`
  are dead; `roads` is the live dial plan (2.1).
- **`web/lint_islands.test.js`** — 182 lines, a real build gate (every
  `app_href`/island seam), run on `node --test`.

---

## 6. What I could not decide without running something

- **`docs/ui/atlas.md` staleness.** The brief says `atlas check` fails at
  `HEAD`; I could not verify it (the check needs `web/node_modules` and a
  Parcel render — a build, out of scope). By inspection every one of the 49
  `web/…` paths the atlas names exists, so the drift is not a missing file;
  it would be a route/store/link change. **Needs `atlas render` + a diff to
  confirm**, then `atlas.md` regenerated.
- **The reach-card door (2.1).** Whether to delete it or to wire it is a
  product decision, not a code one: the endpoints landed (W1–W8, per
  `docs/family_directory.md:3`) and the doc calls the client half optional
  (`:211`). A caller is what is owed — a box publishing its own card, a peer
  GETting it — and the owner's "no compatibility" ruling argues for delete,
  while the cost of re-adding it later is a new route plus a new cache. I
  measured it; I do not rule on it.
- **Sibling coupling (2.2).** `common::init::init`'s only caller is
  `common/tests/pool_backup.rs`, which the savefile-lane sibling is deleting.
  Deleting `init` before that lands would leave `pool_backup.rs`
  uncompilable; deleting it after is free. I cannot see the sibling's tree, so
  I flag the order rather than assume it.
- **The `.gitignore` rows (2.8).** Correct to delete only once the
  home-relative path redesign lands; at `HEAD` each has a live writer.
