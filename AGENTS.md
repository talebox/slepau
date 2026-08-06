# AGENTS.md

Guidance for AI coding agents working in this repository.

## Project Overview

**Slepau** (Lojban for "atoms") is a modular microservices system. It is a Cargo
virtual workspace of independent Rust services ("slepau") plus Svelte web apps,
all served behind an Nginx reverse proxy: requests hit Nginx and are routed to
either static web files or a running Rust service.

Core principles:

- **Self-contained services** — each slepau is an independent microservice with minimal external dependencies.
- **Minimalist design** — prefer lean code over feature-heavy abstractions.
- **Shared utilities** — common patterns live in the `common/` crate (Rust) and `web/common/` (frontend).
- **Human-readable IDs** — Proquint encoding for all IDs (e.g. `babab-dabab`).
- **PASETO over JWT** — token handling uses PASETO v4 (in `auth`).
- **Time-series logging** — activity is tracked via Sonnerie DB in `vreji`.

## Repository Layout

| Path | Purpose |
|------|---------|
| `slepau/` | Rust services (workspace members): `auth`, `chunk`, `media`, `samn`, `vreji`, `lasna`, `zarci` |
| `common/` | Shared Rust crate used by all services |
| `samn-common/` | Git submodule shared with samn |
| `web/` | Svelte/Parcel web apps (`web/apps/*`), shared code in `web/common/` |
| `config/` | Environment variables (dev/prod), shared regex (Rust ↔ JS), Nginx configs |
| `scripts/` | Nushell automation scripts (run/stop/build/deploy) |
| `container/` | Dockerfiles |
| `out/` | Production build output (from `build_all`) |
| `.tmp/` | Local savefiles/cache for debugging/testing |
| `keys/` | Secrets — **gitignored, never commit** |

Note: `samn-common/` is a git submodule — clone with
`git submodule update --init` and commit submodule bumps deliberately.

## Websocket Flow

Every app keeps one WebSocket via `SocketDB` (`web/common/stores/socket.ts`)
to `/<app>/stream` (nginx `sites/stream.part` adds upgrade headers; servers
ping every 20s to keep the proxy connection alive). Protocol types and the
server loop live in `common/src/socket.rs` (`handle_socket`):

- **Request/reply** — client sends `{resource, value?, id?}`; server echoes
  `id` and answers `type: Ok`/`Err`. No `id` = fire-and-forget request.
- **Resource pings** — server broadcasts `{resource}` (no value) over
  `ResourceSender`; app stores react by re-requesting affected views
  (`maybe_request_views`). Broadcasts can be scoped via `users` /
  `close_for_users`.

Service `socket.rs` should only contain resource dispatch — the loop, reply
bookkeeping, ping and broadcast filtering come from `common`. chunk speaks
brotli-binary replies (`SocketOpts.brotli`), everyone else plain text.

## Setup & Commands

Automation uses [Nushell](https://nushell.sh/). Development happens on Linux
(Arch tested); Nginx and ffmpeg are required system dependencies. `media` also
picks up optional converters from the `PATH` at boot — poppler (`pdftoppm`,
`pdfinfo`), `rsvg-convert`/`resvg`, `heif-convert`, `dcraw_emu`, `magick` — each
of which unlocks a source kind (pdf, svg, heic/avif, camera raw). `media` also
has one opt-in serving mode, `MEDIA_XACCEL` (nginx `sendfile()` offload), which
needs `config/nginx/sites/media.internal` pointed at its folders — `run_nginx`
does that. See `docs/media-planner.md`.

```nu
# Bring scripts into scope (do this in every new terminal)
source scripts/source.nu

# Web apps: build and watch for changes
run_web watch

# Nginx reverse proxy (required for the stack to work)
run_nginx

# Run individual Rust services
run_auth
run_chunk
run_media
```

For the full set of commands, read the scripts in `scripts/`
(`build.nu`, `start.nu`, `stop.nu`, `deploy.nu`, `docker.nu`, `status.nu`).

Plain Cargo also works from the workspace root, **but only with the dev
environment loaded** — `REGEX_*` vars are read at compile time (`env!` in
`common/src/utils.rs`), so bare `cargo` fails without them. From a non-nushell
(e.g. an agent's `sh`), wrap commands like this:

```sh
# Loads config/regex.toml + config/dev.toml into the env, then runs the command
nu -c 'source scripts/source.nu; load_env_dev; cargo test -p common'

# Or use the script wrappers, which load the env themselves:
nu -c 'source scripts/source.nu; test common'        # cargo test -p common
nu -c 'source scripts/source.nu; check'              # cargo check (workspace)
nu -c 'source scripts/source.nu; run_chunk'          # run_* / bench also work
nu -c 'source scripts/source.nu; test_e2e'           # full-stack e2e (see docs/testing.md)
```

The Talebox app has its own loop (see `app/readme.md`):

```nu
run_stack              # nginx + auth + chunk + media on :8123, then the app
run_stack --bundled    # …running the binary we ship, on Tauri's asset protocol
stack_up / stack_down  # the throwaway node alone, so both doors share one db
check_app              # bridge.test.js + cargo check/fmt/test for app/
```

**`cargo tauri dev` is not the app we ship.** Without a `devUrl` the Tauri CLI
serves the frontend itself, so the webview runs on `http://127.0.0.1:1430`; a
release runs on `tauri://localhost` — different storage origin, no service
workers, `history.pushState` at the webview's discretion. Anything touching
routing, storage or asset resolution must be verified under `--bundled`.

```sh
cargo check -p <service>      # fast type-check of one service (needs env, see above)
cargo build -p <service>
cargo test -p <service>
cargo fmt                     # respects rustfmt.toml
```

Web (inside `web/`, uses yarn + Parcel):

```sh
yarn watch    # parcel watch --public-url /web
yarn build    # production build, no source maps
```

Note: if a Parcel build fails with a cryptic `hashReferences` error, its
cache is stale — `rm -rf .parcel-cache dist` and build again.

Parcel targets are defined per-app in `web/package.json` (`login`, `auth`,
`chunk`, `talebox`, `emojis`, `vreji`, `samn`, `media`, `zarci`).

## Coding Style

**Read `style.md` first** — it is the authoritative, detailed style guide
written for LLM consumption. Key points:

### Rust

- Formatting: **hard tabs** (width 2), max width 90, `blank_lines_upper_bound = 2` (see `rustfmt.toml`).
- Module layout per service: `main.rs` (init), `lib.rs`, `ends.rs` (axum endpoints), `db.rs`, `validate.rs`, `site.rs`.
- Use workspace dependencies — add versions to the root `Cargo.toml` `[workspace.dependencies]`, then reference with `dep.workspace = true`.
- Common patterns: View/Set/Data structs, `lazy_static` config, `LockedAtomic<T>` for thread-safe state, boxed errors, axum handlers via `axum-macros`.
- Naming: structs PascalCase, functions/modules snake_case, constants SCREAMING_SNAKE, reserved keywords prefixed with `_` (e.g. `_super`, `_type`).

### Frontend (Svelte 4 + TS/JS + SCSS)

- Svelte files PascalCase (`Modal.svelte`), stores suffixed with `$` (`editing_id$`), JS functions camelCase, CSS classes kebab-case/abbreviated (`fc`, `fac`).
- Use Parcel path aliases: `@utils/*`, `@comps/*`, `@stores/*`, `@styles/*`, `@pages/*`, `@deps/*` (mapped to `web/common/`).
- Shared fetch helpers: `fetchE`, `fetchJson` in `web/common/utils/`.

### Cross-cutting

- All IDs are Proquint-encoded — don't introduce UUIDs or numeric public IDs.
- Log meaningful events through the vreji integration.
- Serialization differs between debug and release in places — check `style.md` before changing serde attributes.

## Gotchas

- The stack only works end-to-end with **Nginx + built web files + the running service(s)** all up; a service alone won't serve the UI.
- `/etc/hosts` needs `127.0.0.1 auth.local chunk.local media.local` for local dev (scripts can add it).
- `keys/`, `out/`, `.tmp/`, `dist/` are gitignored — never commit secrets.
- Release profile has `lto = true` and `debug = true` (full debug info kept intentionally).
- ARM cross-compile/deploy flow is documented in `readme.md` ("For arm").

## Validation

Before considering a change done:

1. `cargo check -p <affected-service>` (or whole workspace) compiles cleanly.
2. `cargo fmt --check` passes.
3. Run relevant tests if the touched crate has them (`cargo test -p <crate>`).
4. For web changes, `yarn build` in `web/` succeeds.
