# Testing

How Slepau is tested: layers, commands, conventions, and current status.

## Philosophy

The stack is a protocol over a wire: `{id?, resource?, type?, value?}` JSON
messages (plus brotli-binary in chunk). The test strategy mirrors that —
test the **logic** as pure functions, pin the **wire format** as data, and
reserve full-stack runs for the few things only they can prove (nginx
config, auth cookies). No test frameworks beyond what's built in:

- **Rust**: `cargo test` (libtest), no new dev-dependencies.
- **Web**: `node --test` + `node:assert` (Node ≥ 22.18 strips TS types
  natively). No Vitest/Jest, no DOM emulation.

## Commands

```sh
# Rust — needs the dev env (REGEX_* are compile-time env! vars)
nu -c 'source scripts/source.nu; test common'     # cargo test -p common
nu -c 'source scripts/source.nu; test chunk'      # cargo test -p chunk

# Web — from web/, zero setup (unit tests only, see below for e2e)
yarn test                                          # node --test "common/**/*.test.js"

# Regenerate the cross-language diff fixtures after changing diff_calc
nu -c 'source scripts/source.nu; load_env_dev; cargo test -p common generate_js_fixtures'

# End-to-end: builds + spawns auth/chunk/nginx on test ports (all state
# under .tmp/e2e), runs web/e2e/*.test.js, tears everything down
nu -c 'source scripts/source.nu; test_e2e'            # add --release to test release builds
```

## Layers & status

| Layer | What | Where | Status |
|---|---|---|---|
| Socket loop | `reply`/`encode`/`decode`/`handle_resource` (broadcast filtering, echo-skip, user scoping, brotli, wire-format pinning) | `common/src/socket.rs` tests | ✅ 16 tests |
| Service dispatch | Resource parsing, access control, DB mutation, notify fan-out | each service's `src/socket.rs` tests | ✅ chunk (10), media (12), samn (9), zarci (7) — n/a vreji (no socket) |
| Diff algorithm | `diff_calc` characterization; counter-loop rewrite proven equivalent | `common/src/utils.rs` tests | ✅ |
| Cross-language contract | `diffs.json` fixtures (Rust-generated) applied by the real JS `applyDiff` | `web/tests/fixtures/`, `web/common/utils/diff.test.js` | ✅ — already caught the empty-string line-semantics bug |
| Desync healing | `value_hash` (FNV-1a) on Edit views, client refetch on mismatch | `chunk/src/db/view.rs`, `web/apps/chunk/pages/Edit.svelte` | ✅ |
| Client socket | `SocketDB` state machine (queueing, callbacks, timeouts, reconnect backoff, brotli, store updates) with a `FakeWebSocket` | `web/common/stores/socket.test.js` | ✅ 12 tests |
| Media planner | Normalization idempotence/canonicality, artifact substitution, transform exactness, capability checks, build ETA — all pure, no IO; plus real extractions (pdf page, svg render, waveform, cover art, sprite sheet) where the tool exists | `media/src/db/{plan,probe,extract,task}` tests | ✅ 109 tests, see `docs/media-planner.md` |
| Probe → UI contract | Kind fallback, area-bound `srcset` widths (mirrors `plan::target_dims`), sprite geometry (mirrors `plan::sprite_interval`) | `web/common/utils/media.test.js` | ✅ 5 tests |
| Embedded media keys | The chunk markdown substitution asks for keys media *pre-warms* (same substitution exists in Rust and JS) | `chunk/src/format.rs` tests | ✅ |
| End-to-end | `scripts/e2e.nu`: temp ports/keys/savefiles + real nginx + headless Node client (built-in `WebSocket`/`fetch`, cookie jar that respects `Domain`) | `web/e2e/*.test.js` | ✅ 5 tests |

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
  `XRealIp(IpAddr::V4(Ipv4Addr::LOCALHOST))` build the endpoint context.

### Web unit tests

- Test files colocate as `*.test.js` next to the module; discovered by
  `node --test` from `web/`.
- Modules under test must be **dependency-free and DOM-free** (see
  `common/utils/diff.js`); re-export from the usual module so app imports
  don't change. Node needs explicit extensions (`./diff.js`), Parcel aliases
  (`@utils/*`) don't resolve under Node.
- `svelte/store` works in Node, so stores are testable as long as their
  imports are Node-safe. `SocketDB` takes an optional `make_socket`
  factory (`new SocketDB(url, (u) => new FakeWebSocket(u))`) and absolute
  `ws://` urls skip `window.location`, so it constructs fine in Node.
- TS must be erasable-syntax-only (no enums/namespaces); import types with
  `import type`.

### E2E (`web/e2e/`)

- Driven by `test_e2e` (`scripts/e2e.nu`): builds auth/chunk/gen_key, wipes
  `.tmp/e2e`, generates throwaway PASETO keys, spawns the services on ports
  4121/4122 with temp DB paths, starts a minimal nginx on 8123 (reusing the
  real `sites/slepau.part` + `sites/stream.part`), waits for health, runs
  `node --test web/e2e/*.test.js`, and always tears down. Leftovers from an
  interrupted run are swept by port (`fuser -k`) on the next run.
- Hostname is `chunk.localhost` — `*.localhost` resolves to loopback with no
  `/etc/hosts` dependency; nginx listens on IPv4+IPv6.
- The cookie jar enforces `Domain` manually because Node's fetch doesn't —
  a leak there would hide real cookie-scoping bugs.
- First `register` on the fresh auth DB bootstraps the super admin +
  Default site; admins log in via `/login?admin=true`, site users via
  `/login`.
- Unauthenticated or bad-cookie requests are **downgraded to `public`**, not
  rejected (public notes are readable without login) — assert identity
  (`user` resource), not connection failure.
- Both services rate-limit per IP (burst 5, 2/s). Auth calls are paced
  400ms; chunk HTTP calls (upgrades + PUTs) need a refill pause mid-flow.
- Close every `WebSocket` in tests (`t.after`) — an orphaned open socket
  keeps Node's event loop alive and hangs the runner.

### Wire contracts

- The `SocketMessage` JSON shape is pinned by `wire_format_is_pinned` in
  `common/src/socket.rs`. If a serde attribute changes, that test fails —
  update it deliberately, the frontend depends on the shape.
- `web/tests/fixtures/diffs.json` is **generated** (see Commands); never
  hand-edit. JS asserts `applyDiff(left, diff) === right` for every case.
- FNV-1a (`fnv1a`) exists in both `common/src/utils.rs` and
  `web/common/utils/diff.js` with shared test vectors. `value_hash` is
  serialized as a **string** because u64 loses precision in JS numbers.

## Known gaps (deliberate)

- No DOM/Svelte component tests (would need jsdom or a browser).
- No real-browser E2E (Playwright-class); the harness drives the real
  nginx + services with a headless client instead.
- `cargo test` runs the debug profile; serde paths that differ in release
  are only covered by also running `cargo test --release` or
  `test_e2e --release`.
- The chunk markdown substitution is pinned on the Rust side only; its JS
  mirror (`web/common/utils/formatting.js`) is kept in step by hand. A shared
  fixture would be the `diffs.json` treatment, and hasn't been worth it yet.
- `media_get`'s HTTP edges (X-Accel handoff, `type=auto` + `Vary`,
  `202 + Retry-After`) are covered by the pure functions underneath them and
  were verified by hand against a real nginx; they aren't in an automated
  suite, because media isn't in the e2e harness.
- E2E covers auth+chunk only; media/samn/zarci aren't exercised end-to-end.
