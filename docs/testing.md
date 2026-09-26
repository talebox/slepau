# Testing

How Slepau is tested: layers, commands, conventions, and current status.

## Philosophy

The stack is a protocol over a wire: `{id?, resource?, type?, value?}` JSON
messages (plus brotli-binary in chunk). The test strategy mirrors that —
test the **logic** as pure functions, pin the **wire format** as data, and
reserve full-stack runs for the few things only they can prove (nginx
config, auth cookies). No test frameworks beyond what's built in:

- **Rust**: `cargo nextest` over the libtest binaries (one process per
  test), plus `cargo test --doc` for the doctests nextest doesn't run. No
  test frameworks and no new dev-dependencies — nextest is a runner.
- **Web**: `node --test` + `node:assert` (Node ≥ 22.18 strips TS types
  natively). No Vitest/Jest, no DOM emulation.

## Commands

```sh
# Rust — nextest + doctests, one process per test, a wedge killed at
# 180 s (.config/nextest.toml). Install once:
#   curl -LsSf https://get.nexte.st/latest/linux | tar zxf - -C ~/.cargo/bin
nu -c 'source scripts/source.nu; test unit common'   # nextest -p common, + --doc
nu -c 'source scripts/source.nu; test unit chunk'

# …agent-quiet: compile errors and failure transcripts only, then a verdict
nu -c 'source scripts/source.nu; agent test common'
nu -c 'source scripts/source.nu; agent test talebox first_boot::'

# …with a 10 s leash: the way to find what wedges without waiting minutes
NEXTEST_PROFILE=probe nu -c 'source scripts/source.nu; agent test talebox'

# Web — from web/, zero setup (unit tests only, see below for e2e)
yarn test                                          # node --test "common/**/*.test.js" "apps/**/*.test.js" lint_islands.test.js

# Regenerate the cross-language diff fixtures after changing diff_calc
nu -c 'source scripts/source.nu; load_env_dev; cargo test -p common generate_js_fixtures'

# End-to-end: builds + spawns auth/chunk/nginx on test ports (all state
# under .tmp/e2e), runs web/e2e/*.test.js, tears everything down
nu -c 'source scripts/source.nu; test e2e'            # add --release to test release builds

# The one binary, for real: a suite that boots actual talebox processes,
# drives ceremonies over a pty, and reads real sockets — `agent test talebox`
# runs the whole package (the lib plus `tests/it`, one process per test),
# ~50 s on the dev box under nextest (measured 2026-09-12, docs/testing.md,
# the runner).
nu -c 'source scripts/source.nu; agent test talebox'
nu -c 'source scripts/source.nu; agent test talebox revocation::'

# The matrix (docs/matrix.md): floor A in-process cells + the real client
# core against real chunk doors, ~11 s; --soak N rolls floor C.
nu -c 'source scripts/source.nu; test matrix'

# The shell minus the webview (app_headless) against the stack, with the
# door going dark and back mid-scenario; then the real bridge.js + chunk
# store.js on top of that same bin (lane 2, Node); then the shell behind
# the weather shim (docs/app_testing.md, docs/net_testing.md).
nu -c 'source scripts/source.nu; test app'

# The drill (docs/timeline.md, the camping trip's kit item): a library moves
# in and nothing is
# babysat — a generated corpus (or --from <dir>) through dacru's
# ingest/watch/takeout against one talebox box, then judged: every file
# either carried or written down, the node asked whether it holds them, a
# re-run moving no bytes, kill -9 mid-send converging, the scrub clean and
# the screen as green as a pool of one can be. Minutes at the default corpus
# (the drill row below has the last measured run); the scrub cadence the
# screen waits on is 10 s, not the 45 s it was.
nu -c 'source scripts/source.nu; test drill'
nu -c 'source scripts/source.nu; test drill --gb 2'          # 13,849 files, 2.0GB, ~3 min
nu -c 'source scripts/source.nu; test drill --from ~/Pictures'

# Two nodes: two talebox boxes in two households on one placement doc,
# each behind its own nginx (all state under .tmp/fed). The full lane runs
# M1 + the five walkthroughs (~7 min); `--m1` is the ~70 s smoke. No TTY.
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
| Wire protocol | `SocketMessage`/`MessageType` + the text/brotli codec, incl. wire-format pinning (`op`/`base` omission) | `client/src/proto.rs` tests | ✅ |
| Socket loop | `reply`/`encode`/`decode`/`handle_resource` (broadcast filtering, echo-skip, user scoping, brotli) | `common/src/socket.rs` tests | ✅ |
| Service dispatch | Resource parsing, access control, DB mutation, notify fan-out | each service's `src/socket.rs` tests | ✅ chunk, kurji, samn, zarci — n/a vreji (no socket) |
| Journaled writes | Op-id dedupe ring (incl. backup roundtrip), client-minted creates, `IdTaken`, fast-forward, conflict copies, readers refused, `views/conflicts` | `chunk/src/db/ops.rs` + `chunk/src/socket.rs` tests | ✅ |
| Client journal | FIFO across resources, coalescing (oldest base, newest value, creates stay creates), in-flight entries untouched, every outcome clears, kill -9 + torn record replay, compaction | `client/src/journal.rs` tests | ✅ |
| Client cache | Persist/reopen, corrupt file degrades to empty, optimistic overlay flags pending and prefers newest | `client/src/cache.rs` tests | ✅ |
| Client connection | Node address parsing (incl. ipv6/WG), `auth` cookie extraction, id re-minting, outcome parsing | `client/src/conn/mod.rs` tests | ✅ |
| Token storage | One token, owner-only file, empty file is no token | `client/src/secret.rs` tests | ✅ |
| Diff algorithm | `diff_calc` characterization; counter-loop rewrite proven equivalent | `common/src/utils.rs` tests | ✅ |
| Cross-language contract | `diffs.json` fixtures (Rust-generated) applied by the real JS `applyDiff` | `common/src/utils.rs:generate_js_fixtures`, `web/common/utils/diff.test.js` | ✅ — already caught the empty-string line-semantics bug |
| Desync healing | `value_hash` (FNV-1a) on Edit views, client refetch on mismatch | `chunk/src/db/view.rs`, `web/apps/chunk/pages/Edit.svelte` | ✅ |
| Client socket | `SocketDB` state machine (queueing, callbacks, timeouts, reconnect backoff, brotli, store updates) with a `FakeWebSocket` | `web/common/stores/socket.test.js` | ✅ |
| kurji's planner | Normalization idempotence/canonicality, artifact substitution, transform exactness, capability checks, build ETA — all pure, no IO; plus real extractions (pdf page, svg render, waveform, cover art, sprite sheet) where the tool exists | `kurji/src/db/{plan,probe,extract,task}` tests | ✅ see `docs/kurji_planner.md` |
| Probe → UI contract | Kind fallback, area-bound `srcset` widths (mirrors `plan::target_dims`), sprite geometry (mirrors `plan::sprite_interval`) | `web/common/utils/media.test.js` | ✅ |
| Embedded media keys | The chunk markdown substitution asks for keys kurji *pre-warms* (same substitution exists in Rust and JS) | `chunk/src/format.rs` tests | ✅ |
| End-to-end (stack) | `test e2e` (`scripts/test.nu`) on top of `scripts/stack.nu`: temp ports/keys/savefiles + real nginx (`nginx render stack`, the shipped front-door layout) + headless Node client (built-in `WebSocket`/`fetch`, cookie jar that respects `Domain`); the lane hands the client the family's root and record (and a lane-signed dead-addressed record for the offline halves — key-first has no address road), and readiness waits one door per service, not just the page | `web/e2e/stack.test.js` | ✅ the whole lane green 2026-09-12 (after C4) |
| End-to-end (client core) | The Tuesday test without a phone: offline capture → drain on reunion, kill -9 mid-queue, stale-base conflict copy | `web/e2e/core.test.js` | ✅ the op-replay case was a raw-websocket copy of chunk's dispatch and is gone (2026-09-16) — the property is `chunk/src/socket.rs`'s |
| Public read tier (chunk) | `share: public read` reads **by id and only by id** — no listing, no search, no writes, over HTTP (`/page/{id}`, `/chunks/{id}`) *and* over a logged-out socket, which must answer exactly what HTTP does; and every `/page` answer (not-found too) is a CSP sandbox — `sandbox allow-scripts`: origin null, no cookie, no popups (CHUNK-5, 2026-09-07) | `chunk/src/db/tests.rs`, `chunk/src/ends.rs` (`every_page_is_a_sandbox_and_the_html_still_renders`), `chunk/src/socket.rs` tests | ✅ |
| Public tier (kurji) | A shared link serves originals + already-built artifacts and **schedules nothing**: an unshared id refuses, a failed version still refuses, a transform query builds no work | `kurji/src/db/def.rs`, `kurji/src/ends.rs` tests | ✅ |
| Safety screen | State/headline/reasons off real vreji records — seal age, scrub, GC, the one-household amber, the disk row when the pool folder isn't there yet — and the `status:read` gate (capless refused, status account and super served, an admin refused) | `vreji/src/safety.rs` tests | ✅ |
| End-to-end (media offline) | Acceptance item 8: airplane-mode photo spooled beside the journal, drained over the real `POST /kurji` on reconnect, ambiguous retry deduped by `by_hash`; a second photo is a second photo | `web/e2e/kurji_offline.test.js` | ✅ |
| One binary (`talebox`) | The release artifact booted for real: every carried service on its own port, the embedded dist, a SIGTERM that saves *and* seals, a head from the future refusing the whole node, a missing config prefix refusing to boot; plus the shipped config audited for collisions and the exit hatch through the bin | `slepau/talebox/tests/it/{one_binary,config_audit,cli}.rs`, and `test e2e --one-binary` runs the identical e2e suite against one process | ✅ |
| Release lane + self-update | `GET /release/{latest,apk,artifact/…}` (headers, HEAD, both 404s); the channel moving → stage → promote → save/seal → re-exec; three failed starts → rollback to the kept build + the `release_rollback` record. Driven through the real bin against a throwaway pool and root key | `slepau/talebox/tests/it/release.rs`, `pool/src/tests_release.rs` | ✅ process-level, plus the `pool` crate's own |
| The box, end to end (`tests/it`) | Every `talebox` integration suite in **one** binary (`tests/it/main.rs`, one module per subject): first boot, the join ceremony over a pty, revocation reaching live sockets, recovery from a kit, the exit hatch, the release lane, the config and route audits. Real processes, real ports, no mocks | `slepau/talebox/tests/it/` | ✅ one process each under nextest; the whole `talebox` package ≈50 s (2026-09-12) |
| Two nodes (`test fed`) | The federation as two processes: the join ceremony driven through the real CLI, one connection per pair, a doc signed at north fencing south, the directory answering a bare key and carrying a new epoch between boxes, heads propagating and a wound-back node carried forward again, `/x/{id}` resolving at both rendered nginx doors, and a box whose record address moves still dialing through its card | `scripts/fed.nu` + `test fed` in `scripts/test.nu` | ✅ **2026-09-22: the full lane green — M1 + five walkthroughs, 62 checks.** The `/x/{id}` strip was rewritten the same day: it had asserted the pre-C4 page 307 since it was written (`3aa8f69c`), and no full run met C4 (`c9129b9b`, 2026-09-12 — the lane was stopped by hand the day it landed). Nine legs are printed as pending rather than silently skipped: walkthrough 2's deadline (a lane cannot wait out a real TTL; it wants a mintable short-TTL session), walkthrough 3's partition and staging legs (both boxes record addresses since FED-11, and shared-stage takes only a journalled write — the headless client against a box booted `TALEBOX_STAGE=1` is the driver), walkthrough 4's replay tail (an accepted write is journaled nowhere a demotion can read, so `replay_owed` reports 0/0/0 — kept degraded by ruling, 2026-09-07), and walkthrough 5's five (a pin that costs no epoch, the pin's closure, the journaled-id round trip, home-owned history as provisional, and the conflict-count prediction) |
| The matrix (floor A) | Synthetic scenarios over topology × membership × weather × ops, in-process under paused time with invariants at quiescence: the two-root fork, the poison pill, the epoch chasm, the firehose, the roaming journal, the lagging watcher — catalog, floors and findings in `docs/matrix.md` | `slepau/talebox/src/fed/tests/{matrix,conn_driver}.rs`; the blind hunts in `fed/tests/{blind,conn_blind}.rs`, `blob/tests/blind.rs`, `tests/it/anchor_blind_*.rs` | ✅ `test matrix`; every finding so far fixed red-first |
| The drill (`test drill`) | A library moving in, unattended: a generated corpus (nested folders by year, a size ladder from a note to a 24 MB video, byte-identical duplicates, a `node_modules` for the skip ladder, two symlinks, one unreadable) or a real one via `--from`, through `dacru ingest`/`watch --once`/`takeout` against one `talebox` box. Judged, not narrated — the manifest, the receipt and the node's own have-protocol have to agree, and an empty walk is a failure rather than a pass; a re-run makes zero calls to the blob door, measured at nginx's log; a `kill -9` mid-send converges with nothing lost and nothing extra; the scrub is clean and the screen shows only the one-household amber, which is the strongest thing a pool of one can be | `scripts/drill.nu` + `test drill` in `scripts/test.nu` | ✅ — a default run was 2,112 files / 301.8MB in 5m50s on 2026-09-12 (the library alone 4m10s, most of it sealing originals into the pool; the pre-bytes-half run was ~58 s). Verified to 13,849 files / 2.0GB |
| The shell (`test app`) | `app_headless` — the real `core.rs`/`commands.rs`/`http.rs` with no webview — over the real stack: offline creates and deletes, cached views and bytes, the drain order on reunion, with the door stopped and restarted mid-scenario. Lane 2 puts the app's own JS on that bin: the real `bridge.js` proxied over its stdio, real `SocketDB` and chunk `store.js`, asserting the member's list holds an offline create and drains home. Then the same shell behind the `tcima` shim (slow / silent / flapping) | `web/e2e/shell.test.js`, `web/e2e/webview.test.js` (+ `web/e2e/aliases.mjs`, the Node alias hook), `web/e2e/shell_weather.test.js`, `app/src-tauri/src/bin/headless.rs` | ✅ lanes 1–2 of `docs/app_testing.md`; lane 3 (pixels) has its harness (`web/e2e/pixels/shoot.mjs` — screenshots + a `measurements.json`, run by hand, no assertions or baselines yet) |

## Conventions

### Rust service dispatch tests

Dispatch functions are pure: `Fn(SocketMessage, &SocketCtx) ->
Result<Option<SocketMessage>, String>`. Test them directly, no sockets:

```rust
let (tx_resource, mut rx) = broadcast::channel(16);
let ctx = SocketCtx::new(tx_resource);          // constructor exists for this
let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));  // in-memory
let reply = dispatch(msg, &ctx, &db, &claims, ip)?;               // assert reply
let broadcast = rx.try_recv().unwrap();                           // assert fan-out
```

- Redirect logging or tests pollute the dev vreji DB:
  `std::env::set_var("DB_PATH_LOG", <workspace>/.tmp/test_vreji_db)`
  (must happen before the first `log_*` call; see `chunk/src/socket.rs` tests).
- `UserClaims { user: "john".into(), ..Default::default() }` and
  `ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST))` (`common::client_ip`) build the
  endpoint context.

### The Rust runner: one process per test

`test unit <pkg>` and `agent test [<pkg> [<filter>]]` run `cargo nextest`,
not `cargo test` (install once:
`curl -LsSf https://get.nexte.st/latest/linux | tar zxf - -C ~/.cargo/bin`).
Nextest gives every test its own process, and that is not a detail:

- **No shared process state.** A suite may not lean on a `Once`, a
  `lazy_static` or a fixed `.tmp/` path being the same across tests.
  Per-*test* scratch is `common::test_env::TmpDir`; per-*process* scratch —
  a bootstrap the lazy statics still read after the last test returns — is
  `common::test_env::process_dir(tag)`, which keys the folder by pid + that
  process's start time and sweeps the folders of dead processes on the way
  in. Auth's `test_env`, tavla's, the conn driver's session fixture, kurji's
  media bootstrap, chunk's device registry and pocket, and lanli's session
  keys are the ones that need it; the first time auth's suite met nextest it
  was 184 tests of key-not-found, and kurji's media fixture failed on
  whatever a racing process wiped until it moved.
- **A hang is named, then killed.** `.config/nextest.toml`: a test still
  running at 60 s is reported slow, and three periods (180 s) is the kill —
  the deadlock guard libtest does not have. `NEXTEST_PROFILE=probe` runs the
  same suite with a 10 s leash, so a wedge shows up in seconds.
- **Doctests are separate.** Nextest deliberately does not run them, so the
  wrappers run `cargo test --doc` after a clean nextest pass (skipped when a
  module filter was given — doctests carry no module path).
- **The cargo build lock is not held while tests run.** Cargo holds it for
  the whole of `cargo test`, which is why one wedged `cargo test` on this
  box makes every other agent's cargo command sit on `Blocking waiting for
  file lock`; nextest builds, releases the lock, and runs the binaries
  itself.
- **One worker per core, capped at 128.** `.config/nextest.toml` used to say
  a flat 128, which oversubscribed the 14-core dev box ninefold. Measured
  2026-09-16, the same suite ran **136 s with 20 failures** at 128 threads and
  **63 s with 1** at 14 — over-parallelism buys CPU-starved polls that read
  as flakes, not wall clock (an in-memory test that takes 0.19 s alone took
  23.7 s, and one `it` cell took 124 s and failed). `test-threads =
  "num-cpus"` with every test in a `capped` group (`max-threads = 128`) is
  `min(num-cpus, 128)`: nextest's `test-threads` has no arithmetic, and a
  group is the only place it takes a max. That cap is also what keeps a
  384-core box inside the 1024 soft fd limit.
- **`-p <crate>` can silently skip tests.** A feature-gated module is only
  compiled when something in the *build* turns the feature on, and one
  package's build does not see the other members: `client`'s `conn` half (71
  tests, the websocket and its deadlines) is `#[cfg(feature = "conn")]`, so
  `agent test client` runs 212 of that crate's 283 tests where a
  `--workspace` run runs them all. samn's suite is the same trap one level
  down — its whole lib and its 23 tests sit behind `radio`
  (`slepau/samn/Cargo.toml`) — so `agent test samn` and `test unit samn`
  name the feature themselves, and a `--workspace` run prints a note that
  the suite is outside it rather than reporting a pass over nothing.

### Known red: lanli's second sweep

`tests/it/lanli.rs::the_look_remembers_and_answers_in_your_words`
asserts, at `lanli.rs:934`, that a later sweep re-reads nothing
(`last_pass.look_calls == 0`). Under `cargo nextest` — one process per
test — it reproducibly observes `1`, and the librarian's stub upstream
really was asked once more. It passes under one-process `cargo test`,
which is why it was green until the runner changed; the suspicion is a
sweep that starts between the first `look` and its cache write, so the
next pass doesn't see the entry yet. **The promise is right and the test
is right to be red until that window is closed** — found 2026-09-11,
unfixed.

### Web unit tests

- Test files colocate as `*.test.js` next to the module; discovered by
  `node --test` from `web/`.
- Modules under test must be **dependency-free and DOM-free** (see
  `web/common/utils/diff.js`); re-export from the usual module so app imports
  don't change. Node needs explicit extensions (`./diff.js`), Parcel aliases
  (`@utils/*`) don't resolve under Node.
- `svelte/store` works in Node, so stores are testable as long as their
  imports are Node-safe. `SocketDB` takes an optional `make_socket`
  factory (`new SocketDB(url, (u) => new FakeWebSocket(u))`) and absolute
  `ws://` urls skip `window.location`, so it constructs fine in Node.
- TS must be erasable-syntax-only (no enums/namespaces); import types with
  `import type`.

### E2E (`web/e2e/`)

- Driven by `test e2e` (`scripts/test.nu`), which brings the stack up through
  `scripts/stack.nu` — the same harness `app stack` uses: builds
  auth/chunk/kurji/gen_key, wipes `.tmp/e2e`, generates throwaway PASETO keys,
  spawns the services on ports 4121/4122/4123 (the `stack` lane, `+120` off
  `config/routes.toml`) with temp DB paths, starts nginx on 8123, waits for
  health, runs `node --test`, one fixed-order invocation per file (the list
  in `scripts/test.nu` — the seven acceptance files, `shell.test.js` and
  `webview.test.js` belong to `test app`), and always tears down.
  Leftovers from an interrupted run are swept by port (`fuser -k`) on the next
  run.
- The nginx config is `nginx render stack` (`scripts/nginx.nu`) written fresh
  into `.tmp/e2e` — the **same front-door layout** the app and the guest door
  get, so the suite exercises the routing we ship instead of a hand-written
  minimal conf. Hence the api lives under its service prefix:
  `/chunk/chunks`, not `/chunks`.
- Hostname is `chunk.localhost` — `*.localhost` resolves to loopback with no
  `/etc/hosts` dependency; nginx listens on IPv4+IPv6.
- The cookie jar enforces `Domain` manually because Node's fetch doesn't —
  a leak there would hide real cookie-scoping bugs.
- First `register` on the fresh auth DB mints the box's first super;
  everyone after arrives by invite (`POST /auth/invites` as the super,
  `POST /auth/invite` to redeem). Everyone logs in via `/login` — role is
  a field on the user, not a door.
- Unauthenticated or bad-cookie requests are **downgraded to `public`**, not
  rejected (public notes are readable without login) — assert identity
  (`user` resource), not connection failure.
- Both services rate-limit per IP (one cell per 2s, burst 5). The harness
  sets `RATE_LIMIT_FACTOR=1000`, which is effectively off: the suite drives
  the stack far harder than a family does, and a bucket firing mid-drain
  tests the limiter instead of the protocol. `common::utils::rate_limit`
  applies the factor; production defaults to 1.
- Test **files run one at a time, in a fixed order** (one `node --test`
  invocation per file in `test.nu`), because there is one stack, one rate limiter,
  and the *first* register mints the super. `node --test <glob>`
  sorts files and runs them concurrently, which silently reorders that
  bootstrap — the failure looks like an unrelated `AuthError`.
- Close every `WebSocket` in tests (`t.after`) — an orphaned open socket
  keeps Node's event loop alive and hangs the runner. The same goes for
  spawned `client_headless` processes: `core.test.js` keeps a registry and
  kills the survivors in a global `after`, so a *failing* test fails
  instead of hanging.
- Response bodies read once: an assertion message like
  `` `got: ${await res.text()}` `` is built **eagerly**, so it consumes the
  body even when the assertion passes. `core.test.js` has a `read(res)`
  helper that reads once and returns `{status, text, json}`.

### E2E: the client core (`web/e2e/core.test.js`)

Drives `client_headless` (built by `test e2e`, path in `E2E_CORE_BIN`) — the
client core with no webview attached. JSON lines in on stdin, JSON lines
out on stdout, logs on stderr:

```jsonc
{"cmd": "login", "user": "carla", "pass": "…"}
// A whole value: line 1, a body, and the block that claims the id. An
// editor's field save is the same command against `chunks/<id>/patch`,
// with `{title, body, parents}` for a value (`docs/notes.md`).
{"cmd": "write", "resource": "chunks/babab_dabab/value", "value": "# Note\n\nid: babab_dabab\n", "base": "…"}
{"cmd": "pending"}   // → {"event":"pending","count":1,"resources":[…],"state":"offline"}
```

- The lane boots the core key-first: `TALEBOX_ROOT` (the stack's root key)
  and `TALEBOX_RECORD` (its signed `fed/doc.json`) from `test.nu`, with
  `TALEBOX_DATA` holding the family's leaves (journal, spool, cache and
  token under `families/<root>/`). **Airplane mode is the same family with
  its box at an unreachable address** (`http://127.0.0.1:1`, via the
  lane-signed `E2E_DEAD_RECORD`), and "the network returns" is a fresh
  process over the *same* data dir — which is also how the journal's
  durability gets tested for real. `TALEBOX_AT` (one address, no family)
  is `client_headless`'s test instrument for `honesty.test.js`'s Gate,
  and nothing else: every lane boots from a key.
- Ids are proquint-encoded u32s: 16 consonants (`bdfghjklmnprstvz`, 4 bits)
  alternating with 4 vowels (`aiou`, 2 bits), `cvcvc` per quint, two quints
  joined by `_`. Get the alphabet wrong and chunk answers
  `'…' is not a ChunkId`, which is the server being right.
- The op-replay case **was** here and is gone (2026-09-16): it drove the raw
  websocket rather than the core, so it could only restate chunk's dispatch.
  The property (same op twice → `created` then `duplicate`, same id, applied
  once) is pinned in-process at
  `slepau/chunk/src/socket.rs:a_replayed_op_applies_once`, and the real-door
  retry is `kurji_offline.test.js`'s.
- Filter socket replies by `id`: an edit also broadcasts, so an inbox count
  is not a reply count.

### The two-node lane (`fed up`, `test fed`)

M1's first deliverable, and every later federation milestone's acceptance
runs on it. Two `talebox` binaries, two households, one placement doc —
not a harness: two more entries in `config/routes.toml`'s lane table
(`fed_north` +140 / nginx 8140, `fed_south` +160 / nginx 8160), two more
`nginx render` flavors, and `scripts/fed.nu` on top of the same
`spawn_service` / pid-file bookkeeping `stack.nu` already had.

| | north | south |
|---|---|---|
| lane | `fed_north` | `fed_south` |
| node door (`TALEBOX_WEB_SOCKET`) | 4140 | 4160 |
| auth / chunk / kurji / vreji | 4141-4144 | 4161-4164 |
| nginx | **8140** | **8160** |
| household | `north` | `south` |
| tier | root — holds the pen | member |
| `addrs` in the doc | `http://127.0.0.1:8140` | none |

Two lane entries and not one: a lane *is* one offset (`lane_offset`
returns a scalar, `route_ports` builds one map from it), so two boxes on
one host are two lanes by construction. The table says so where the
numbers are.

**What is shared and what isn't** is the one thing this lane can't detect
for you, so it is a table in `scripts/fed.nu`'s header: `K_FAMILY`
(seals), `K_ROOT`/`K_ROOT_PUB` (signs the doc) and the PASETO keyring are
**one family's**, shared; `K_NODE` (signs heads, proves the box on the
wire) and `POOL_HOUSEHOLD` are **per box**. Same node key and `Doc::check`
refuses the doc outright; same household and `copies:2 × households` can
never be satisfied, which is why the two are named for their households.

**The join is out-of-band, and deliberately so.** `fed up` runs the real
ceremony before either process starts:

1. `talebox doc init --household north` — mints the family key, north's
   node key and the family root key, signs epoch 1.
2. `talebox doc init --household south`, **same root key** — this is how
   south's `node_pk` comes out of the tool that owns it rather than
   being invented.
3. `talebox doc show --body` on both — the signed TOML.
4. The edit: one body naming both, north keeping `addrs` and south having
   none. That is not decoration — `fed::should_dial` reads it, and it is
   what makes south dial north and north never dial south.
5. `talebox doc sign --file join.toml` on north → epoch 2.
6. `talebox doc push` on north, then the delivery it prints: copy north's
   `fed/doc.json` into south's `fed/`.

Step 6 is a file copy because `deliver` in `slepau/talebox/src/doc.rs`
has no wire behind it yet and says so. It could not be a wire push in any
case: the handshake checks a peer against *the doc*, so before the join
each box would refuse the other. Everything after the join is on the
wire, which is the part under test.

- **M1's acceptance is ~70 s and that is its floor; the full lane (M1 +
  the five walkthroughs) is ~7 min** (`scripts/test.nu`). Beacons ride a 20 s cadence
  (`fed::BEACON_SECS`) and a doc converges by *delivery* — north re-reads
  the signed file on its own tick, then hands it over when it next hears
  south beacon an older epoch. Two independent ticks, so anything under
  ~40 s is a pass that would flake; `wire_round` is 90 s and every wait
  goes through `fed_until`.
- **Assertions are Nushell, not `node --test`.** Nothing here needs a
  websocket client: the observable surfaces are `talebox doc show`, the
  pool's `heads/<dataset>/high.json`, the two rendered nginx doors and the
  wire's own log lines. A JS runner would have bought a second language
  for zero coverage.
- **The connection checks ask `talebox status`** (`fed_status_of`), the
  merged `fed/*` view — a peer with a row there is a peer this box heard.
  The log is still read for the walkthroughs' sentences (`fed_log_count`:
  "has lost the pen", "SHARED STAGE"), which have no structured surface.
- Every check runs even after one fails (`fed_check` returns 0/1 and the
  suite sums them), because on a lane this slow "and the other five?" is
  worth the wait. One non-zero exit at the end, teardown always.
- `fed up` wipes `.tmp/fed` first: a cold start every time, so a
  federation that only works on a directory it has already run in fails
  here rather than in a year.
- The rollback check winds north's high-water back to 1 behind its own
  back — a restored backup, a rolled-back disk — and asserts two things:
  south does **not** follow it down (its high-water is a floor;
  `Heads::accept` refuses anything at or below it) and south carries
  north back up on the next comparison.
- The lane does **not** build `web/dist`. Nothing it asserts is a static
  file, and `build web` is a minute the lane doesn't need; the doors
  serve whatever dist is already there.

### Red/green confidence

The rules the `talebox` suites already half-practised, written down because
they are what makes a green run mean something. They apply to every new
test in the tree, Rust or JS.

- **Positive controls stay.** Any suite whose assertions share one
  instrument keeps one test that proves the instrument can say *failed*.
  `revocation::the_reader_can_tell_a_closed_socket_from_a_quiet_one` is
  the pattern: every other test there reads "the socket closed" off the
  same helper, so one test kills the box outright and asserts the helper
  notices. Without it, a helper that never reports anything makes the
  whole suite green.
- **No needle-in-the-log assertions on generic words.**
  `join_ceremony`'s decline test documents the trap: `"refused"` matched
  three unrelated lines, so the assertion passed on a box that had never
  been declined. Prefer structured signals — exit codes, HTTP statuses —
  and where a ceremony has only prose, assert a single line the code owns
  verbatim (`first_boot: declined`), not a word it happens to contain.
- **Deadlines are polls, not sleeps.** `until(...)` and
  `Node::wait_for_line` everywhere; no new test gets a bare `sleep`. A
  sleep is a guess that is either slow or flaky and usually both, and it
  is the reason a suite drifts to minutes.
- **Cadence and cost are knobs on the shipped loop, never a second
  loop.** Two exist, both set only by `tests/it/node/mod.rs`:
  `TALEBOX_JOIN_POLL_MS` (the joiner's 5 s poll, 200 ms under test) and
  `ARGON2_LIGHT` (argon2 at the cheapest legal parameters, for the ~25
  process tests that pay 2-4 production hashes each to reach a subject
  about sockets or routing). `it::config_audit::no_shipped_config_can_turn_a_test_knob_on`
  fails if either name appears anywhere under `config/`. A knob a config
  can turn on is a setting, not a test knob.
- **Ports come from `node::free_port`**, which hands each number out once
  per process. Twenty boxes booting at once in one binary is enough for
  bind-`:0`-and-release to collide, and a lost race reads as "connection
  refused" from somewhere unrelated.
- **No test may mutate the process environment.** Everything in
  `tests/it` shares a process, and a child inherits its parent's env, so
  a `set_var` hands every box another thread is spawning a config it
  never asked for. `Conf::resolve_from` exists so the config audit can
  resolve a shipped `.toml` without one.

### Each harness keeps only the assertions it alone can make

Four things can prove something about `talebox`, and they cost between a
millisecond and several minutes. **A claim belongs to the cheapest one that
can make it honestly**, and the expensive ones stop restating it — a lane
that re-proves what `cargo test` already did buys nothing and is charged
for in minutes every time somebody runs it.

| harness | can only it say it | cost |
|---|---|---|
| `cargo test -p talebox --lib` | every *decision*: the door's routing table, the doc layer, the wire's dispatch and dial rules, the joiner's parse — plus real sockets, in-process, through two channels | ~1 s |
| …its weathered fed tests (paused time, seeded) | the *protocol under weather*: convergence through drop/reorder/dup, flap timing, asymmetric silence, backoff bounds against a half-open door — whole-loop, over `fed::weather` + the connector seam (docs/net_testing.md, instrument 1) | ~1 s, virtual hours |
| `--test it` in-process (`door.rs`) | what the router *answers*: status, headers, bytes, off `talebox::web::routes` with no listener. This is what `src/lib.rs` is for | ~0 s |
| `--test it` process suites | what only a real process has: a pty ceremony, SIGTERM sealing, a socket's lifetime, the CLI's exit code | ~50 s total |
| `test fed` / `test e2e` | what only several boxes behind **rendered nginx** have: `/x/{id}` at real doors, cross-node blobs, a walkthrough end to end — and, with `fed up --weather` / `stack up --weather`, the *stack under weather*: TCP/TLS/nginx/SocketDB realities behind the `tcima` shim, fixed profiles only | minutes |

Worked example, and the one that set the rule: "exactly one connection per
pair" and "the handshake refused a stranger" were log greps in `test fed`
until `fed::tests::{exactly_one_side_of_a_pair_dials,
a_second_connection_to_the_same_peer_is_dropped,
the_handshake_refuses_an_unenrolled_key}` pinned all three over real
sockets in a second — and pinned them *positively*, where the lane could
only assert the absence of a phrase. They are gone from the lane.

### Weathered seeds, and where a failing one goes

Every weathered test (`fed/tests.rs`'s weather section) takes a **seed**
and prints it in the panic message; `the_seed_soak` (`#[ignore]`d) loops a
batch of them for whoever wants to burn ten seconds before a release:

```sh
nu -c 'source scripts/source.nu; load_env_dev; cargo test -p talebox --lib fed::tests::the_seed_soak -- --ignored'
```

The promotion convention, in the order a failure walks it:

1. **A failing seed becomes a named test** — a `#[tokio::test]` that calls
   the scenario with that literal seed, named for what it caught, the way
   `dropped_reordered_and_duplicated_messages_converge` is the pinned form
   of one bad afternoon.
2. Seeds reproduce with *high probability, not certainty* — tokio's
   scheduler is not deterministic. **A named seed that stops reproducing is
   demoted to a `Vec<Wire>` fixture** driving `inbound` directly, which
   depends on nothing the scheduler does. The fixture is the
   reproducibility floor; the weathered run is the instrument.
3. Fixed seeds and fixed profiles only in the lanes — a multi-minute lane
   that flakes is a lane nobody runs. The lottery lives in the paused-time
   suite, where a ticket costs milliseconds and prints its number.

### Wire contracts

- The `SocketMessage` JSON shape is pinned by `wire_format_is_pinned` and
  `journaled_write_wire_format_is_pinned` in `client/src/proto.rs` (the
  types moved there so the app core can share them; `common::socket`
  re-exports them). If a serde attribute changes, those tests fail —
  update them deliberately, the frontend depends on the shape.
- `op`/`base` are optional and omitted when absent, so a client that sends
  neither gets exactly the old parse (`legacy_message_parses_without_op_or_base`).
  Two write shapes ride it: `chunk`'s `edit_broadcasts_diff_and_view`
  exercises the whole-value door unchanged (the raw editor's and the
  mount's), and the field editor's is `a_patch_edits_the_fields_and_keeps_the_block`
  (`docs/notes.md`, "Writes are field-shaped").
- `diffs.json` is **generated** by `common/src/utils.rs:generate_js_fixtures`
  (see Commands); never hand-edit. JS asserts `applyDiff(left, diff) === right`
  for every case.
- FNV-1a (`fnv1a`) exists in both `common/src/utils.rs` and
  `web/common/utils/diff.js` with shared test vectors. `value_hash` is
  serialized as a **string** because u64 loses precision in JS numbers.

## Known gaps (deliberate)

- No DOM/Svelte component tests (would need jsdom or a browser).
- No real-browser E2E (Playwright-class); the harness drives the real
  nginx + services with a headless client instead. **Closing both of these
  for the app is planned and designed** — a headless shell lane and a
  pixels lane, see `docs/app_testing.md`.
- `cargo test` runs the debug profile; serde paths that differ in release
  are only covered by also running `cargo test --release` or
  `test e2e --release`.
- The chunk markdown substitution is pinned on the Rust side only; its JS
  mirror (`web/common/utils/formatting.js`) is kept in step by hand. A shared
  fixture would be the `diffs.json` treatment, and hasn't been worth it yet.
- `media_get`'s HTTP edges (X-Accel handoff, `type=auto` + `Vary`,
  `202 + Retry-After`) are covered by the pure functions underneath them and
  were verified by hand against a real nginx; they aren't in an automated
  suite.
- **kurji is in the e2e harness but has no e2e suite of its own.**
  `stack up` starts it (port 4123, nginx `/kurji/`) because acceptance item 8
  needs a real `by_hash` on the other end of a real POST — so what is
  covered is the *upload drain*, from `kurji_offline.test.js`, and nothing
  else kurji serves. samn and zarci aren't started at all, and the
  librarian is not part of the default stack either: lanli is
  `optional = true` in `routes.toml` and a lane that dials it asks for it
  (`stack up --services auth,chunk,kurji,lanli` — the pixels lane does).
- The one-binary lane runs the *same* e2e suite, not a different one
  (`test e2e --one-binary`): it proves the packaging, not new behavior.
  What only `tests/it/release.rs` covers is the release lane and the
  self-update, and it drives the bin directly rather than through nginx.
- A self-update's `release_update` record is written with
  `vreji::log_node_now` because an `exec` doesn't flush the queued log
  writer. Any *other* record still in that queue when a node re-execs is
  lost, and nothing tests for it — the queue is deliberately best-effort.
- The Tauri shell (`app/`) has no automated *webview-engine* run: the
  webview matrix (WebKitGTK, Android System WebView) is a manual tax, and
  the Android lane needs an SDK/NDK the harness doesn't have. Its *seams*
  are driven headless by `test app`: `web/e2e/shell.test.js` over
  `app_headless` (lane 1), and `web/e2e/webview.test.js`, which puts the
  real `bridge.js`/`SocketDB`/`store.js` on that same bin (lane 2, Node —
  no browser, no wry). What is still by hand is pixels, and the engine
  facts a browser can't have: the asset protocol, `tauri://localhost`
  storage, `pushState` under wry — lane 3 of `docs/app_testing.md`.
- `client`'s `conn` loop now has the fake transport it was waiting for: a
  test-only connector seam (`Config::connector`, the same shape as
  `fed::Node`'s) hands the session a websocket over an in-memory pipe,
  and paused-time tests in `conn/mod.rs` pin the reply-timeout re-send (the
  stall and the flap). The reconnect/backoff path itself is still only
  exercised by the e2e run — the seam makes that test cheap to write
  when it earns its keep.
- **Two things the two-node lane is named for and does not assert**:
  - *"A ping re-requests a view across nodes"* — the join exists now
    (`common::node::Plane`: each carried service's `ResourceSender` is
    joined to the wire's ping plane by `Slepau::with_resource`), but no
    lane asserts a view re-requested at south after a save at north; the
    `media_firehose` cell in `docs/matrix.md`'s floor B is where that
    assertion is planned to land.
  - *The doc-fence timing* is asserted as "within 90 s", not "~instantly".
    Delivery is one beacon comparison away by design; a tighter bound
    would be testing the scheduler.
- The lane's `/x/{id}` strip pins C4's routing decision with a **real
  note**, not only with shapes that don't exist. A note written at north
  (the pen) through M1's own session opens at north's door — 200, no
  redirect — and the same id at south is the **honest 404** in chunk's
  own words, never a 307 to the pen. `babab` is no kind's shape (chunk's
  ids are `u32` proquints, kurji's `u64`), so it is the door's own
  `nobody()` line; the Pi's `<node>-babab` keeps an address-less owner's
  id in the strip, resolved (404) at the door instead of dialed at a box
  nobody can reach. What the lane still cannot show is a **200 at a
  *foreign* door**: the record's `[datasets.chunk] write` puts chunk's
  index in the one-writer mailbox lane (`slepau/talebox/src/union.rs`,
  `lane()`), so the pen's facts never fan out and a member box has no
  replica of a note to serve. That a replica at another door serves a
  peer's id is `slepau/talebox/src/web/tests.rs:a_peers_id_resolves_here_while_its_owner_is_down`
  and its neighbours' business, plus the matrix cells'.
- Nothing in the two-node lane exercises the **wire's loss behaviour**
  (dropped, reordered, duplicated messages), and it shouldn't: a real
  socket is the wrong place to inject a drop on purpose. That lives in
  `slepau/talebox/src/fed/tests.rs` over a `Link::pair`.
- The network's third state — *up but bad* — now has both of its
  instruments (docs/net_testing.md): the seeded, paused-time weather suite
  in `fed/tests.rs` (instrument 1) and the `tcima` shim behind
  `fed up --weather` / `fed weather` and `stack up --weather`
  (instrument 2). The app-lane door variants (slow/silent/flapping) are
  built — `web/e2e/shell_weather.test.js` against the weathered twin the
  `test app` lane now boots — and all green: their finding (a write
  whose reply died in a sub-45 s silence or a flap was stranded until a
  reconnect) is fixed in `client/src/conn/mod.rs` — the timed-out op is
  eligible again and the drain re-arms — and pinned at the cheap layer
  too, by `conn`'s paused-time stall/flap tests over its new connector
  seam. What remains of the plan: scripted fed-lane *checks* under weather
  (half-open recovery through real `CONNECT_SECS`, the 20 s ping against
  nginx's proxy timeouts under storm latency — today those are by-hand
  `fed weather` sessions).
- Wall-clock aging (`pool::now_secs`, `PEER_DOWN_SECS`) escapes the
  weathered suite's paused clock, so peer-aging assertions stay on real
  time until a `test_clock` seam is worth its weight — said in
  `fed/tests.rs`'s weather section too.
