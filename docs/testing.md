# Testing

How Slepau is tested: layers, commands, conventions, and current status.

## Philosophy

The stack is a protocol over a wire: `{id?, resource?, type?, value?}` JSON messages (plus brotli-binary in chunk). Test the **logic** as pure functions, pin the **wire format** as data, and reserve full-stack runs for what only they can prove (nginx config, auth cookies). No frameworks beyond what's built in: Rust is `cargo nextest` over the libtest binaries (one process per test) plus `cargo test --doc`; web is `node --test` + `node:assert` (Node ≥ 22.18 strips TS types natively) — no Vitest/Jest, no DOM emulation.

## Commands

```sh
# Rust — nextest + doctests, one process per test, a wedge killed at 180 s (.config/nextest.toml).
nu -c 'source scripts/source.nu; test unit common'   # nextest -p common, + --doc
nu -c 'source scripts/source.nu; test unit chunk'
nu -c 'source scripts/source.nu; agent test common'  # agent-quiet: verdicts only
nu -c 'source scripts/source.nu; agent test talebox first_boot::'
NEXTEST_PROFILE=probe nu -c 'source scripts/source.nu; agent test talebox'  # 10 s leash

# Web — from web/, zero setup (unit tests only)
yarn test                                          # node --test "common/**/*.test.js" "apps/**/*.test.js" lint_islands.test.js

# Regenerate the cross-language diff fixtures after changing diff_calc
nu -c 'source scripts/source.nu; load_env_dev; cargo test -p common generate_js_fixtures'

# Stack e2e: builds + spawns auth/chunk/nginx on test ports (state .tmp/e2e), runs web/e2e/*.test.js, tears down
nu -c 'source scripts/source.nu; test e2e'            # add --release to test release builds

# The one binary, for real: actual talebox processes, ceremonies over a pty, real sockets
nu -c 'source scripts/source.nu; agent test talebox'
nu -c 'source scripts/source.nu; agent test talebox revocation::'

# The matrix (docs/matrix.md): floor A in-process cells + the real client core against real chunk doors, ~11 s
nu -c 'source scripts/source.nu; test matrix'         # --soak N rolls floor C

# The shell minus the webview (app_headless) over the stack, door going dark and back; then the real
# bridge.js + chunk store.js on that bin (lane 2, Node); then behind the weather shim (docs/app_testing.md)
nu -c 'source scripts/source.nu; test app'

# The drill (docs/timeline.md, the camping trip's kit item): a generated corpus (or --from <dir>) through
# dacru's ingest/watch/takeout against one box, then judged — every file carried or written down, a re-run
# moving no bytes, kill -9 mid-send converging, the scrub clean, the screen one-household amber
nu -c 'source scripts/source.nu; test drill'
nu -c 'source scripts/source.nu; test drill --gb 2'          # 13,849 files, 2.0GB, ~3 min
nu -c 'source scripts/source.nu; test drill --from ~/Pictures'

# Two nodes on one placement doc, each behind its own nginx (state .tmp/fed): M1 + the five walkthroughs
# (~7 min), `--m1` the ~70 s smoke. No TTY.
nu -c 'source scripts/source.nu; test fed'            # --release works here too

# …or the same lane by hand, to poke at it
nu -c 'source scripts/source.nu; fed up'              # -> :8140 and :8160
nu -c 'source scripts/source.nu; fed doc'             # what each box believes
nu -c 'source scripts/source.nu; fed status'
nu -c 'source scripts/source.nu; fed down'
```

## Layers & status

| Layer | What | Where | Status |
|---|---|---|---|
| Wire protocol | `SocketMessage`/`MessageType` + text/brotli codec, incl. `op`/`base` omission | `client/src/proto.rs` tests | ✅ |
| Socket loop | `reply`/`encode`/`decode`/`handle_resource`: broadcast filtering, echo-skip, user scoping, brotli | `common/src/socket.rs` tests | ✅ |
| Service dispatch | Resource parsing, access control, DB mutation, notify fan-out | each service's `src/socket.rs` tests | ✅ chunk, kurji, lanli, samn, tavla, zarci — n/a vreji |
| Journaled writes | Op-id dedupe ring, client-minted creates, `IdTaken`, fast-forward, conflict copies, readers refused | `chunk/src/db/ops.rs` + `chunk/src/socket.rs` tests | ✅ |
| Client journal | FIFO, coalescing (oldest base, newest value, creates stay creates), every outcome clears, kill -9 + torn-record replay, compaction | `client/src/journal.rs` tests | ✅ |
| Client cache | Persist/reopen, corrupt file degrades to empty, optimistic overlay flags pending | `client/src/cache.rs` tests | ✅ |
| Client connection | Address parsing (ipv6/WG), `auth` cookie extraction, id re-minting, outcome parsing | `client/src/conn/mod.rs` tests | ✅ |
| Token storage | One token, owner-only file, empty file is no token | `client/src/secret.rs` tests | ✅ |
| Diff algorithm | `diff_calc` characterization; counter-loop rewrite proven equivalent | `common/src/utils.rs` tests | ✅ |
| Cross-language contract | `diffs.json` (Rust-generated) applied by the real JS `applyDiff` | `common/src/utils.rs:generate_js_fixtures`, `web/common/utils/diff.test.js` | ✅ |
| Desync healing | `value_hash` (FNV-1a) on Edit views, client refetch on mismatch | `chunk/src/db/view.rs`, `web/apps/chunk/pages/Edit.svelte` | ✅ |
| Client socket | `SocketDB` state machine with a `FakeWebSocket`: queueing, callbacks, timeouts, backoff | `web/common/stores/socket.test.js` | ✅ |
| kurji's planner | Normalization idempotence, artifact substitution, transform exactness, capability checks, ETA — pure; plus real extractions | `kurji/src/db/{plan,probe,extract,task}` tests | ✅ see `docs/kurji_planner.md` |
| Probe → UI contract | Kind fallback, area-bound `srcset` widths, sprite geometry (mirrors `plan::*`) | `web/common/utils/media.test.js` | ✅ |
| Embedded media keys | The chunk substitution asks for keys kurji *pre-warms*, Rust and JS alike | `chunk/src/format.rs` tests | ✅ |
| End-to-end (stack) | `test e2e`: temp ports/keys/savefiles + real nginx (`nginx render stack`) + headless Node client; key-first boot; readiness one door per service | `web/e2e/stack.test.js` | ✅ green 2026-09-12 |
| End-to-end (client core) | Offline capture → drain on reunion, kill -9 mid-queue, stale-base conflict copy | `web/e2e/core.test.js` | ✅ op-replay case gone 2026-09-16 |
| Public read tier (chunk) | `share: public read` reads **by id and only by id** — no listing, no search, no writes, over HTTP *and* a logged-out socket; every `/page` answer is a CSP sandbox (CHUNK-5) | `chunk/src/db/tests.rs`, `chunk/src/ends.rs` (`every_page_is_a_sandbox_and_the_html_still_renders`), `chunk/src/socket.rs` tests | ✅ |
| Public tier (kurji) | A shared link serves originals + already-built artifacts and **schedules nothing** | `kurji/src/db/def.rs`, `kurji/src/ends.rs` tests | ✅ |
| Safety screen | State/headline/reasons off real vreji records — seal age, scrub, GC, the one-household amber — and the `status:read` gate | `vreji/src/safety.rs` tests | ✅ |
| End-to-end (media offline) | Acceptance item 8: airplane-mode photo drained over the real `POST /kurji`, ambiguous retry deduped by `by_hash` | `web/e2e/kurji_offline.test.js` | ✅ |
| One binary (`talebox`) | The release artifact for real: every service on its port, embedded dist, SIGTERM saves *and* seals, a future head refuses the node, the exit hatch; shipped config audited | `slepau/talebox/tests/it/{one_binary,config_audit,cli}.rs`; `test e2e --one-binary` | ✅ |
| Release lane + self-update | `GET /release/{latest,apk,artifact/…}`; channel → stage → promote → save/seal → re-exec; three failed starts → rollback + `release_rollback` | `slepau/talebox/tests/it/release.rs`, `pool/src/tests_release.rs` | ✅ process-level |
| The box, end to end (`tests/it`) | Every `talebox` integration suite in **one** binary (`tests/it/main.rs`): first boot, pty join ceremony, revocation reaching live sockets, a kit recovery, the exit hatch, the release lane, the audits | `slepau/talebox/tests/it/` | ✅ ≈50 s (2026-09-12) |
| Two nodes (`test fed`) | Two processes: the join ceremony through the real CLI, one connection per pair, a doc signed at north fencing south, the directory carrying a new epoch, heads propagating, a wound-back node carried forward, `/x/{id}` at both rendered doors | `scripts/fed.nu` + `test fed` in `scripts/test.nu` | ✅ **2026-09-22: full lane green, 62 checks**; nine legs print pending |
| The matrix (floor A) | Synthetic scenarios over topology × membership × weather × ops, in-process under paused time with invariants at quiescence | `slepau/talebox/src/fed/tests/{matrix,conn_driver}.rs`; blind hunts in `fed/tests/{blind,conn_blind}.rs`, `blob/tests/blind.rs`, `tests/it/anchor_blind_*.rs` | ✅ `test matrix`; findings fixed red-first |
| The drill (`test drill`) | A corpus through `dacru ingest`/`watch --once`/`takeout` against one box; manifest, receipt and have-protocol must agree; a re-run makes zero blob-door calls; `kill -9` mid-send converges; the scrub is clean | `scripts/drill.nu` + `test drill` in `scripts/test.nu` | ✅ 2,112 files / 301.8MB in 5m50s (2026-09-12); verified to 13,849 / 2.0GB |
| The shell (`test app`) | `app_headless` (real `core.rs`/`commands.rs`/`http.rs`, no webview) over the real stack, door stopped and restarted; then the app's own JS on that bin (lane 2); then behind the `tcima` shim | `web/e2e/shell.test.js`, `web/e2e/webview.test.js` (+ `web/e2e/aliases.mjs`), `web/e2e/shell_weather.test.js`, `app/src-tauri/src/bin/headless.rs` | ✅ lanes 1–2; lane 3 (pixels) harness only, by hand |

## Conventions

### Rust service dispatch tests

Dispatch functions are pure: `Fn(SocketMessage, &SocketCtx) -> Result<Option<SocketMessage>, String>`. Test them directly, no sockets:

```rust
let (tx_resource, mut rx) = broadcast::channel(16);
let ctx = SocketCtx::new(tx_resource);          // constructor exists for this
let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));  // in-memory
let reply = dispatch(msg, &ctx, &db, &claims, ip)?;               // assert reply
let broadcast = rx.try_recv().unwrap();                           // assert fan-out
```

- Redirect logging or tests pollute the dev box's log:
  `common::test_env::own_home()`, before the first `log_*` call, takes this
  process's own home and points `TALEBOX_DATA` at it, empty — the log DB is
  one of the files that lands there (see `chunk/src/socket.rs` tests).
- `UserClaims { user: "john".into(), ..Default::default() }` and
  `ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST))` (`common::client_ip`) build the
  endpoint context.

### The Rust runner: one process per test

`test unit <pkg>` and `agent test [<pkg> [<filter>]]` run `cargo nextest`, not `cargo test` (install once: `curl -LsSf https://get.nexte.st/latest/linux | tar zxf - -C ~/.cargo/bin`).

- **A spawned sibling binary comes from this run.** `env!("CARGO_BIN_EXE_*")`
  exists only for the same package's bins; a test driving another crate's
  binary (`talebox`'s blind suites spawn `dacru`) resolves it from the run's
  own `<target>/<profile>/` and builds it on demand — one shared helper,
  `slepau/talebox/tests/it/dacru.rs`. An ancestor walk would find the parent
  checkout's stale binary instead, and a `CARGO_TARGET_DIR` run would look
  green off it.

- **No shared process state.** No `Once`/`lazy_static`/fixed `.tmp/` shared
  across tests. Per-*test* scratch is `common::test_env::TmpDir`;
  per-*process* scratch is `common::test_env::process_dir(tag)`, keyed by pid +
  start time and sweeping dead processes' folders (auth, tavla, the
  conn-driver session fixture, kurji's media bootstrap, chunk's registry and
  pocket, lanli's session keys need it).
- **A hang is named, then killed.** `.config/nextest.toml`: 60 s reports slow,
  180 s kills; `NEXTEST_PROFILE=probe` runs the same suite with a 10 s leash.
- **Doctests are separate** — run after a clean nextest pass, skipped under a
  module filter (doctests carry no module path).
- **The cargo build lock is not held while tests run.** `cargo test` holds it
  for its whole run, wedging every other agent's cargo; nextest builds,
  releases, and runs the binaries itself.
- **One worker per core, capped at 128.** `test-threads = "num-cpus"` with a
  `capped` group (`max-threads = 128`) is `min(num-cpus, 128)`; the CPU-bound
  `fed::tests::matrix::` cells get their own `matrix = { max-threads = 4 }`.
- **`-p <crate>` can silently skip tests.** A feature-gated module compiles
  only when the *build* turns the feature on: `client`'s `conn` half is
  `#[cfg(feature = "conn")]` (`agent test client` runs 215 of 291 tests where
  `--workspace` runs all); samn's lib and its 23 tests sit behind `radio`, so
  `agent test samn` and `test unit samn` name the feature, and `--workspace`
  prints a note rather than a pass over nothing.

### Web unit tests

- Test files colocate as `*.test.js` next to the module; discovered by `node
  --test` from `web/`.
- Modules under test must be **dependency-free and DOM-free** (see
  `web/common/utils/diff.js`); re-export so app imports don't change. Node
  needs explicit extensions (`./diff.js`); Parcel aliases don't resolve under
  Node.
- `svelte/store` works in Node. `SocketDB` takes an optional `make_socket`
  factory and absolute `ws://` urls skip `window.location`.
- TS must be erasable-syntax-only (no enums/namespaces); import types with
  `import type`.

### E2E (`web/e2e/`)

- `test e2e` brings the stack up through `scripts/stack.nu` (the harness `app
  stack` uses): builds auth/chunk/kurji/tavla/gen_key, wipes `.tmp/e2e`,
  generates
  throwaway PASETO keys, spawns the services on 4121/4122/4123/4128 with temp
  DB paths, starts nginx on 8123, waits for health, runs `node --test` one file
  at a time, always tears down. Interrupted runs are swept by port (`fuser
  -k`) next run. (`tavla_sync.test.js` drives the chat's doors and stream on
  the real stack; the other suites never dial it.)
- The nginx config is `nginx render stack` into `.tmp/e2e` — the **same
  front-door layout** the app and guest door get, so the api lives under its
  service prefix (`/chunk/chunks`, not `/chunks`). Hostname `chunk.localhost`;
  the cookie jar enforces `Domain` manually because Node's fetch doesn't.
- First `register` on the fresh auth DB mints the first super; everyone after
  arrives by invite, and everyone logs in via `/login` — role is a field on
  the user, not a door. Unauthenticated/bad-cookie requests are **downgraded
  to `public`**, not rejected: assert identity (`user` resource), not
  connection failure. `RATE_LIMIT_FACTOR=1000` makes the per-IP limits
  effectively off.
- Test **files run one at a time, in a fixed order** (one `node --test`
  invocation per file): one stack, one rate limiter, and the *first* register
  mints the super; a glob runs files concurrently and silently reorders that
  bootstrap.
- Close every `WebSocket` (`t.after`) and kill spawned `client_headless`
  processes in a global `after`, so a *failing* test fails instead of hanging.
- Response bodies read once: `` `got: ${await res.text()}` `` is built
  **eagerly** and consumes the body even on a pass; `core.test.js`'s
  `read(res)` reads once and returns `{status, text, json}`.

### E2E: the client core (`web/e2e/core.test.js`)

Drives `client_headless` (built by `test e2e`, path in `E2E_CORE_BIN`) — the client core with no webview. JSON lines in on stdin, out on stdout, logs on stderr:

```jsonc
{"cmd": "login", "user": "carla", "pass": "…"}
// A whole value: line 1, a body, and the block that claims the id. An
// editor's field save is the same command against `chunks/<id>/patch`,
// with `{title, body, parents, access}` for a value (`docs/notes.md`).
{"cmd": "write", "resource": "chunks/babab_dabab/value", "value": "# Note\n\nid: babab_dabab\n", "base": "…"}
{"cmd": "pending"}   // → {"event":"pending","count":1,"resources":[…],"state":"offline"}
```

- Key-first: `TALEBOX_ROOT` + `TALEBOX_RECORD` from `test.nu`, `TALEBOX_DATA`
  holding the family's leaves. **Airplane mode is the same family with its box
  at an unreachable address** (`http://127.0.0.1:1`, via the lane-signed
  `E2E_DEAD_RECORD`); "the network returns" is a fresh process over the *same*
  data dir. `TALEBOX_AT` is `honesty.test.js`'s Gate instrument and nothing
  else: every lane boots from a key.
- Ids are proquint-encoded u32s: 16 consonants (`bdfghjklmnprstvz`)
  alternating with 4 vowels (`aiou`), `cvcvc` per quint, two quints joined by
  `_`.
- The op-replay case **was** here and is gone (2026-09-16): the property (same
  op twice → `created` then `duplicate`, applied once) is pinned in-process at
  `slepau/chunk/src/socket.rs:a_replayed_op_applies_once`; the real-door retry
  is `kurji_offline.test.js`'s. Filter socket replies by `id`: an edit also
  broadcasts, so an inbox count is not a reply count.

### The two-node lane (`fed up`, `test fed`)

M1's first deliverable and every later federation milestone's acceptance. Two `talebox` binaries, two households, one placement doc — not a harness: two more `config/routes.toml` lane entries, two more `nginx render` flavors, and `scripts/fed.nu` on the same `spawn_service`/pid-file bookkeeping `stack.nu` had. A lane *is* one offset, so two boxes on one host are two lanes.

| | north | south |
|---|---|---|
| lane | `fed_north` | `fed_south` |
| node door (`TALEBOX_WEB_SOCKET`) | 4140 | 4160 |
| auth / chunk / kurji / vreji | 4141-4144 | 4161-4164 |
| nginx | **8140** | **8160** |
| household | `north` | `south` |
| tier | root — holds the pen | member |
| `addrs` in the doc | `http://127.0.0.1:8140` | none |

`family.k`, `root.k`/`root.pub` and the PASETO keyring are **one family's**, shared — flat files in the box's home (`common::home::file`); `node.k` and `POOL_HOUSEHOLD` are **per box** — the same node key and `Doc::check` refuses the doc, the same household and `copies:2 × households` can never be satisfied. **The join is out-of-band, deliberately:** `fed up` runs the real ceremony first (north mints the family and root keys and signs epoch 1; south inits with the *same* root key; one edited body names both, north keeping `addrs`; north signs epoch 2; north's `fed/doc.json` is copied into south's `fed/` — a file copy because `deliver` has no wire yet, and could not have: the handshake checks a peer against *the doc*). Everything after the join is on the wire, which is the part under test.

- **M1 is ~70 s and that is its floor; the full lane is ~7 min.** Beacons ride
  20 s (`fed::BEACON_SECS`) and a doc converges by *delivery* over two
  independent ticks, so anything under ~40 s would flake; `wire_round` is 90 s
  and every wait goes through `fed_until`.
- **Assertions are Nushell, not `node --test`:** `talebox doc show`,
  `heads/<dataset>/high.json`, the rendered doors and the wire's log lines.
  Connection checks ask `talebox status` (`fed_status_of`); the log is read
  only for the walkthroughs' sentences (`fed_log_count`).
- Every check runs even after one fails (`fed_check` returns 0/1, the suite
  sums); one non-zero exit at the end, teardown always. `fed up` wipes
  `.tmp/fed` first — a cold start every time.
- The rollback check winds north's high-water back to 1 behind its own back
  and asserts south does **not** follow it down (its high-water is a floor)
  and carries north back up on the next comparison.
- The lane does **not** build `web/dist`: nothing it asserts is a static file.
- **Nine legs print as pending, not silently skipped:** walkthrough 2's
  deadline (a lane cannot wait out a real TTL — it wants a mintable short-TTL
  session); walkthrough 3's partition and staging legs (both boxes record
  addresses since FED-11; shared-stage takes only a journalled write — the
  headless client against a box booted `TALEBOX_STAGE=1` is the driver);
  walkthrough 4's replay tail (an accepted write is journaled nowhere a
  demotion can read, so `replay_owed` reports 0/0/0 — kept degraded by ruling,
  2026-09-07); walkthrough 5's five (a pin that costs no epoch, the pin's
  closure, the journaled-id round trip, home-owned history as provisional, the
  conflict-count prediction).

### Red/green confidence

The rules that make a green run mean something; they apply to every new test.

- **Positive controls stay.** A suite whose assertions share one instrument
  keeps one test that proves the instrument can say *failed* —
  `revocation::the_reader_can_tell_a_closed_socket_from_a_quiet_one` is the
  pattern. A helper that never reports anything makes the whole suite green.
- **No needle-in-the-log assertions on generic words.** `join_ceremony`'s
  decline test documents the trap: `"refused"` matched three unrelated lines.
  Prefer structured signals (exit codes, HTTP statuses); where a ceremony has
  only prose, assert a single line the code owns verbatim.
- **Deadlines are polls, not sleeps.** `until(...)` and `Node::wait_for_line`
  everywhere; no new test gets a bare `sleep`.
- **Cadence and cost are knobs on the shipped loop, never a second loop.** Two
  exist, both set only by `tests/it/node/mod.rs`: `TALEBOX_JOIN_POLL_MS` and
  `ARGON2_LIGHT`.
  `it::config_audit::no_shipped_config_can_turn_a_test_knob_on` fails if
  either name appears anywhere under `config/`.
- **Ports come from `node::free_port`**, one number per process
  (bind-`:0`-and-release collides twenty boxes deep).
- **No test may mutate the process environment.** `tests/it` shares a process
  and a child inherits its parent's env; `Conf::resolve_from` exists so the
  config audit can resolve a shipped `.toml` without one.

### Each harness keeps only the assertions it alone can make

**A claim belongs to the cheapest harness that can make it honestly**, and the expensive ones stop restating it.

| harness | can only it say it | cost |
|---|---|---|
| `cargo test -p talebox --lib` | every *decision*: the door's routing table, the doc layer, the wire's dispatch and dial rules, the joiner's parse — plus real sockets, in-process, through two channels | ~1 s |
| …its weathered fed tests (paused time, seeded) | the *protocol under weather*: convergence through drop/reorder/dup, flap timing, asymmetric silence, backoff bounds against a half-open door (docs/net_testing.md, instrument 1) | ~1 s, virtual hours |
| `--test it` in-process (`door.rs`) | what the router *answers*: status, headers, bytes, off `talebox::web::routes` with no listener | ~0 s |
| `--test it` process suites | what only a real process has: a pty ceremony, SIGTERM sealing, a socket's lifetime, the CLI's exit code | ~50 s |
| `test fed` / `test e2e` | what only several boxes behind **rendered nginx** have: `/x/{id}` at real doors, cross-node blobs, a walkthrough end to end — and, under `--weather`, the *stack under weather* behind the `tcima` shim | minutes |

"Exactly one connection per pair" and "the handshake refused a stranger" were log greps in `test fed` until `fed::tests::{exactly_one_side_of_a_pair_dials, a_second_connection_to_the_same_peer_is_dropped, the_handshake_refuses_an_unenrolled_key}` pinned all three over real sockets in a second — positively, where the lane could only assert an absence.

### Weathered seeds, and where a failing one goes

Every weathered test (`fed/tests.rs`'s weather section) takes a **seed** and prints it in the panic message; `the_seed_soak` (`#[ignore]`d) loops a batch:

```sh
nu -c 'source scripts/source.nu; load_env_dev; cargo test -p talebox --lib fed::tests::the_seed_soak -- --ignored'
```

1. **A failing seed becomes a named test** — a `#[tokio::test]` calling the
   scenario with that literal seed, named for what it caught.
2. Seeds reproduce with *high probability, not certainty* — tokio's scheduler
   is not deterministic. **A named seed that stops reproducing is demoted to a
   `Vec<Wire>` fixture** driving `inbound` directly: the fixture is the
   reproducibility floor, the weathered run is the instrument.
3. Fixed seeds and fixed profiles only in the lanes; the lottery lives in the
   paused-time suite, where a ticket costs milliseconds and prints its number.

### A flake is a bug, and it lands in the code

A cell that passes alone and fails under load is a defect with a witness, not
weather. Three in one day (2026-10-04), and only one of the three was the
test's fault:

- `anchor_blind_views::a_whole_home_ingest_mints_zero_conversions_and_leaves_the_gallery_alone`
  took its baseline while the dropped file's own prewarm was still landing (a
  drop is its own demand signal, `slepau/kurji/src/ends.rs::media_post`) and
  blamed the ingest for the artifact. The cell now waits on kurji's `tasks`
  resource — the box's own "done" — with the negative window unchanged.
- `talebox::it lanli::the_look_remembers_and_answers_in_your_words` saw a
  proquint where a filename belongs: lanli's sweep filed a record kurji says
  is *still arriving* (`slepau/kurji/src/db/mod.rs::Media::still_arriving`,
  "no view holds it, no count, page or edge includes it"). Production was
  wrong; the sweep mirrors the predicate, and a nameless *drop* — the one
  crossing the box does show — is still filed.
- `samn socket::tests::views_nodes_single` (and its sibling
  `views_nodes_replies`) answered the "unknown node" value for a node that was
  there: `views.rs::node_previews`' dropoff measured each record's age to
  `now`, so a selection of one made that record's own age the whole window and
  dropped it with 98.98 % probability — the read survived only inside the
  seed's own wall-clock second. The window is the records' own span now, and
  the newest is never dropped.

The two rules all three obey: **an assertion on state a background writer owns
waits on that writer's own signal** (never a longer deadline, never a sleep),
and **a reader mirrors the writer's membership predicate** rather than
inventing one. `docs/matrix.md` keeps the load-flaky record.

### Wire contracts

- The `SocketMessage` JSON shape is pinned by `wire_format_is_pinned` and
  `journaled_write_wire_format_is_pinned` in `client/src/proto.rs` (the types
  moved there so the app core can share them; `common::socket` re-exports
  them). If a serde attribute changes, those tests fail — update deliberately.
- `op`/`base` are optional and omitted when absent
  (`a_plain_message_without_op_or_base_parses` — a browser's plain message,
  a live shape). Two write shapes ride it:
  `edit_broadcasts_diff_and_view` (whole-value) and the field editor's
  `a_patch_edits_the_fields_and_keeps_the_block` (`docs/notes.md`, "Writes are
  field-shaped").
- `diffs.json` is **generated** by `common/src/utils.rs:generate_js_fixtures`;
  never hand-edit. FNV-1a exists in both `common/src/utils.rs` and
  `web/common/utils/diff.js` with shared vectors; `value_hash` is serialized
  as a **string** because u64 loses precision in JS numbers.

## Known gaps (deliberate)

- No DOM/Svelte component tests and no real-browser E2E (Playwright-class);
  the harness drives the real nginx + services with a headless client. Closing
  both for the app is `docs/app_testing.md`.
- `cargo test` runs the debug profile; release-only serde paths are covered by
  `cargo test --release` or `test e2e --release`.
- The chunk markdown substitution is pinned Rust-side only; its JS mirror
  (`web/common/utils/formatting.js`) is kept in step by hand.
- `media_get`'s HTTP edges (X-Accel handoff, `type=auto` + `Vary`, `202 +
  Retry-After`) are covered by the pure functions underneath them, verified by
  hand against a real nginx — not in an automated suite.
- **kurji has no e2e suite of its own** — covered is the upload drain
  (`kurji_offline.test.js`) and nothing else kurji serves. samn and zarci
  aren't started; lanli is `optional = true` in `routes.toml`, and a lane that
  dials it asks for it (`stack up --services auth,chunk,kurji,lanli` — pixels
  does).
- The one-binary lane runs the *same* e2e suite (`test e2e --one-binary`): it
  proves packaging, not new behavior. Only
  `slepau/talebox/tests/it/release.rs` covers the release lane and
  self-update, driven directly rather than through nginx.
- A self-update's `release_update` record is written with
  `vreji::log_node_now` because an `exec` doesn't flush the queued log writer;
  any *other* record still queued when a node re-execs is lost, untested.
- The Tauri shell has no automated *webview-engine* run (WebKitGTK, Android
  System WebView are a manual tax; the Android lane needs an SDK/NDK the
  harness doesn't have). Its *seams* are driven headless by `test app`; still
  by hand are pixels and the engine facts a browser can't have — the asset
  protocol, `tauri://localhost` storage, `pushState` under wry (lane 3 of
  `docs/app_testing.md`).
- `client`'s `conn` loop has a test-only connector seam (`Config::connector`)
  and paused-time tests pin the reply-timeout re-send; the reconnect/backoff
  path itself is still only exercised by the e2e run.
- **Two things the two-node lane is named for and does not assert:** a ping
  re-requesting a view across nodes (the `media_firehose` cell in
  `docs/matrix.md`'s floor B is where that lands), and the doc-fence timing
  (asserted as "within 90 s" — a tighter bound would test the scheduler).
- The lane's `/x/{id}` strip pins C4's routing with a **real note**: a note
  written at north opens at north's door (200, no redirect) and the same id at
  south is the honest 404 in chunk's own words, never a 307. A **200 at a
  *foreign* door** is still unshown — the record's `[datasets.chunk] write`
  puts chunk's index in the one-writer mailbox lane
  (`slepau/talebox/src/union.rs`, `lane()`), so the pen's facts never fan out.
  That a replica at another door serves a peer's id is
  `slepau/talebox/src/web/tests.rs:a_peers_id_resolves_here_while_its_owner_is_down`
  and the matrix cells' business.
- Nothing in the two-node lane exercises the wire's loss behaviour — a real
  socket is the wrong place to inject a drop on purpose; that lives in
  `slepau/talebox/src/fed/tests.rs` over a `Link::pair`.
- The third network state — *up but bad* — has both instruments
  (`docs/net_testing.md`): the seeded paused-time weather suite in
  `fed/tests.rs` and the `tcima` shim behind `fed up --weather` / `stack up
  --weather`. The app-lane door variants are built and green; their first
  finding (a write whose reply died in a sub-45 s silence was stranded until
  reconnect) is fixed in `client/src/conn/mod.rs` and pinned by `conn`'s
  paused-time stall/flap tests. What remains: scripted fed-lane *checks* under
  weather (half-open recovery through real `CONNECT_SECS`, the 20 s ping
  against nginx's proxy timeouts under storm — today by-hand `fed weather`
  sessions).
- Wall-clock aging (`pool::now_secs`, `PEER_DOWN_SECS`) escapes the weathered
  suite's paused clock; peer-aging assertions stay on real time until a
  `test_clock` seam is worth its weight.
