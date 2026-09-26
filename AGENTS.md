# AGENTS.md

Guidance for AI coding agents working in this repository.

> **Last swept against the tree: 2026-09-26.** When a claim here has drifted,
> fix this file — a stale AGENTS.md costs every agent that reads it. The
> docs' own doctrine lives in `docs/best_practices.md` §9: one owner per
> fact, the rule and the why rather than the mechanism, a witness rather
> than a line number, a date on every perishable.

## Project Overview

**Slepau** (Lojban for "atoms") is a modular microservices system. It is a Cargo
virtual workspace of independent Rust services ("slepau") plus Svelte web apps,
all served behind an Nginx reverse proxy: requests hit Nginx and are routed to
either static web files or a running Rust service.

Core principles:

- **Self-contained services** — each slepau is an independent microservice with minimal external dependencies.
- **Minimalist design** — prefer lean code over feature-heavy abstractions.
- **Shared utilities** — common patterns live in the `common/` crate (Rust) and `web/common/` (frontend).
- **Human-readable IDs** — Proquint encoding for all IDs (e.g. `babab_dabab`; the separator is `_`, never `-`).
- **PASETO over JWT** — token handling uses PASETO v4 (in `auth`).
- **Time-series logging** — activity is tracked via Sonnerie DB in `vreji`.

## Repository Layout

| Path | Purpose |
|------|---------|
| `slepau/` | Rust services (workspace members): `auth`, `chunk`, `kurji`, `vreji`, `tavla`, `lanli`, `progra`, `samn`, `zarci`, `lasna`, and `talebox` — the one binary that carries every slepau marked `node = true` in `routes.toml`, and owns the CLI (`doc`, `spine`, `status`, the exit hatch) |
| `client/` | The client core: wire protocol (`proto`), journal, cache, one connection home. No axum, no server deps — the app, dacru and the stages consume it |
| `pool/` | The sealed content-addressed pool: seal/heads/scrub/GC, escrow, exit hatch, release channels; `pool` CLI = `talebox`'s subcommands |
| `smuni/` | Derivable meaning, portable (`docs/smuni.md`): the floor rules, the near-dup ladder, the vector sidecar, the judgment cache — and the static embedder whose weights ride the binary. A library with no door, no state and no network; lanli is its first consumer |
| `dacru/` | The filesystem door: a FUSE client that mounts chunk as files, plus `ingest`/`adopt`/`watch` (a client, forever — not a slepau; see `docs/dacru.md`) |
| `tcima/` | The network-weather shim behind `fed up --weather` / `stack up --weather` (`docs/net_testing.md`) |
| `app/` | The Tauri 2 shell — **its own cargo workspace**, excluded from the root one (`app/readme.md`) |
| `common/` | Shared Rust crate used by all services (`socket`, `spine`, `federation`, `wire`, `node`, `vreji`) |
| `notci/` | The note's words and shape: line 1 is the title, the props block is the tail (`docs/notes.md`). One crate, three consumers — `common` re-exports it as `common::note`, and client and dacru link it directly |
| `docs/` | Design docs and plans — **the index is `docs/readme.md`** (every doc, its kind and status); `docs/family.md` (the record, discovery) and `docs/replication.md` (the merge engine) are the design of record for the family data plane — **built in waves (C0–C4, W1–W8, F0–F7), 2026-09-12**; `docs/timeline.md` §2 names what remains; the record's own specification is `docs/doc_format.toml`, and `docs/notes.md` is the design of record for a note — its shape, the `id:` claim, and the field clients; `docs/tales/` are stories with their own process — leave them alone |
| `samn-common/` | Git submodule shared with samn |
| `web/` | Svelte/Parcel web apps (`web/apps/*`), shared code in `web/common/` |
| `config/` | Environment variables (dev/prod), shared regex (Rust ↔ JS), the routing table `routes.toml`, and the nginx templates it renders against (`nginx/nginx.conf`, `nginx/mime.types`, `nginx/parts/`) |
| `scripts/` | Nushell automation scripts (dev/stack/fed/test/build/app/release/agent), incl. `nginx.nu`, the one nginx renderer |
| `container/` | `talebox.dockerfile`, the one binary's image |
| `out/` | Build artifacts (`build node` → `out/bin_node[_<target>]/talebox`) |
| `.tmp/` | Local savefiles/cache for every lane — and a **live dacru mount and data dir** (`.tmp/dacru*`); never wipe it wholesale |
| `keys/` | Secrets — **gitignored, never commit** |

Note: `samn-common/` is a git submodule — clone with
`git submodule update --init` and commit submodule bumps deliberately.

## Multi-Step / Multi-Phase Plans

When executing a plan with multiple steps or phases (with or without subagents), keep this in mind:

- **Subagents block.** When working as Zed, spawning subagents — parallel or otherwise — blocks the orchestrator until they finish. Plan phases accordingly: batch independent subagent work into one parallel wave rather than dribbling out sequential spawns, and don't expect to do other work while a wave runs
- Autonomously commit after each appropriate seam/step in the plan.
- **Commit before a pause.** A harness that is restarted reaps the worktree of any agent whose branch has no commits, and an agent resumed without its worktree edits the *shared* checkout instead — silently, since its cwd simply falls back there. A commit is what survives; uncommitted edits do not. If you are resumed and `git worktree list` does not show your branch, stop and say so rather than working where you landed.
- **The safety net is for work, never for scratch.** A reaped worktree is auto-committed for you (`mush <mush@local>`, `mush #N: …`), so a harness, a benchmark, a debug driver or a probe left in the tree rides into history with the work — the feel instrument did exactly that (`c3faf1c8`) and took a second commit to take back out. Keep scratch in `.tmp/` (gitignored) or delete it before the run ends. If an instrument deserves the tree, say so explicitly and clean it as a deliberate change — real paths, a header, no throwaway name — the way the pixels lane's `shoot.mjs` and `seed.mjs` did.
- **Worktrees are ephemeral.** When working as Claude in a git worktree (`.claude/worktrees/…`, a `worktree-agent-*` branch), the worktree is scratch, not a home: commit there, then merge the branch into `master` and remove both the worktree and the branch (`git worktree remove <path>`, `git branch -d <branch>`; if the worktree grew submodule clones git refuses the remove — `rm -rf` the path and `git worktree prune` instead) as soon as the merge lands. If a merge can't happen yet (conflicts, unfinished work), say so explicitly in the report and leave the branch — never leave a merged worktree lying around, and never do lasting work in one that only lives there.
- Be efficient but thorough while implementing (this is a fine line, tread it carefully).

## Websocket Flow

Every app keeps one WebSocket via `SocketDB` (`web/common/stores/socket.ts`)
to `/<app>/stream` (nginx's `stream.part` adds upgrade headers; servers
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

**A service's surface is a table**, not a hand-rolled router
(`common/src/resource.rs`). One `common::resources!` block declares an enum
and its table together, one row per resource:

```rust
Value = "chunks/{id}/value" (ReadWrite),   // `{id?}` may be left off,
ValueDiff = "chunks/{id}/value/diff" (Push),  // `{path*}` takes the rest
```

`Chunk::find(&m.resource)` binds the `{…}` segments; `hit.parse("id", |v| …)`
takes the caller's own refusal, because those sentences go over the wire.
Dispatch then matches on the **variant**, so a row with no arm is a compile
error. `Mode` says what the resource is: `Read`, `Write`, `ReadWrite`, `Ask`
(a value in and a value back), `Push` (a name the node only broadcasts under)
and `Refused` (the catch-all that ends a family, so the refusal can say why).

The same table writes the browser's copy — `web/common/stores/resources/
<service>.ts`, committed, rewritten and checked by the table's own test
(`socket::table::the_browsers_copy_is_fresh`). Adding a resource is one row;
renaming one has to get past `every_name_a_client_sends_still_resolves`, the
generated file's diff, and that service's `.test.js`.

**chunk is across; the others are not yet.** kurji, samn and zarci still walk
a split string with `pop_front`; lanli and tavla match whole names and
`strip_prefix`. Their bodies stay where they are when they move — the sweep
replaces each service's dispatch and nothing else.

## Shell & island navigation

The shell (`web/apps/talebox/shell.js`) is one Svelte root for the chrome,
plus a separate root per island swapped into `#island`.

**The swap hangs off the URL moving, not off the caller.** One history seam
(`web/apps/talebox/seam.js`: `pushState` + `replaceState` wrapped, plus
`popstate`) calls `cross()` for every URL move under `/app`, whoever moved it
— a delegated `<a>` click, a `<Link>`, a bare `navigate()`, a raw
`history.pushState`, the back button. So **`navigate()` anywhere is a swap**,
and there is no longer a way to move the URL and leave the old island mounted
with no route for it. `seam.test.js` pins the mechanism (fires on
push/replace/pop, silent under `hold`, never swallows the wrapped call).

Two shapes of crossing, differing only in when the URL moved: `cross(to)`
raises the cover *then* moves it (the click delegator), `cross()` catches up
with a move that already happened (the seam, `popstate`). `hold(fn)` is the
one escape hatch — it moves the URL without waking the seam, for a caller
doing the swap itself: the dive, which brings its own screen-sized gear
instead of the shell's slab.

Still prefer **an ordinary `<a href>`** built with `app_href(name,
"/app/...")` (`@stores/registry`) for a cross-island link — not because a
router link blanks the page any more, but because an `<a>` keeps middle-click,
new-tab and "copy link address", and because `app_href` is the one spelling
that also works on an app's own door, where `/app/chunk/...` doesn't exist and
there is no shell to swap anything. `web/lint_islands.js` reports literal
crossings and `Link` reports computed ones at dev time; both are **advisory**
now — they print, they don't fail. See `Identity.svelte`'s Settings and the
mark in `Shell.svelte`.

## Setup & Commands

Automation uses [Nushell](https://nushell.sh/). Development happens on Linux
(Arch tested); Nginx and ffmpeg are required system dependencies. `kurji` also
picks up optional converters from the `PATH` at boot — poppler (`pdftoppm`,
`pdftotext`, `pdfinfo`), `rsvg-convert`/`resvg`, `heif-convert`, `dcraw_emu`,
`magick` — each of which unlocks a source kind (pdf pages, pdf text, svg,
heic/avif, camera raw). `kurji` also
has one opt-in serving mode, `MEDIA_XACCEL` (nginx `sendfile()` offload), which
needs the rendered `sites/media.internal` aliases pointed at its folders —
`dev up`/`dev nginx` read them from `config/kurji/dev.toml`; other flavors take
`nginx render <flavor> --media-dir <path> --media-cache-dir <path>`. See
`docs/kurji_planner.md`.

All routing lives in **`config/routes.toml`** (ports, pages, websockets, media
routing, the front door's contents, per-lane port offsets: `dev` +0 with nginx
on 8000, `docker` +500, `stack` +120 with nginx on 8123) and is rendered by
**`scripts/nginx.nu`** (`nginx render dev|server|device|stack`) into a
disposable prefix directory. No nginx config is hand-edited or rewritten in
place; `nginx check` renders every flavor and runs `nginx -t` on it.

**Suites lease a shift, so parallel agents can run the same lane.**
`stack up`/`fed up` take an exclusive *shift* (`scripts/lease.nu`) before they
derive a port: shift 0 keeps the familiar doors, the next run moves the whole
lane family by +1000 (step 200, up to +4800), and its home moves to
`.tmp/<lane>/<shift>` so nothing shares a db, pool or pid file. The shift is
exported as `TALEBOX_LANE_SHIFT` and read by `lane_offset`/`route_ports`/
`nginx render`, so every consumer follows without knowing. `dev status --all`
lists leased runs; `dev down --all` kills them and releases their shifts.
A stale lease (dead shell, no live lane pid files) is reclaimed automatically;
`TALEBOX_LANE_SHIFT=<n>` pins one deliberately.

```nu
# Bring scripts into scope (do this in every new terminal)
source scripts/source.nu
commands                     # every command this gives you, with descriptions
commands nginx               # …filtered; `help <command>` has the parameters

# The whole dev box in one command: founds the box (mints the family root and
# signs the epoch-1 record — a box with no record refuses to mint a
# session, so `dev doc` runs first), renders nginx, starts `yarn watch`,
# spawns auth+chunk+kurji+vreji+tavla+lanli in the background, then nginx on
# :8000. No sudo, no /etc/hosts — `*.localhost` is loopback.
dev up                       # -> http://talebox.localhost:8000
dev up auth chunk            # just these; --node for the one binary
dev doc                      # the founding on its own; quiet when the record exists
dev claim <user>             # the first account on a freshly founded box
dev logs                     # tail .tmp/run/*.log
dev status                   # what's up, from the pid files (--all: every lane)
dev down                     # tears down exactly what `dev up` started
up / down / status           # the same three, one word each (daily.nu)

# Or the pieces, one terminal each, for focused work
dev web watch                # web apps: build and watch for changes
dev nginx                    # nginx alone (--port 80 --sudo for the real door)
dev service auth
dev service chunk
dev service kurji
dev dacru login <user>       # the filesystem door against the dev lane (data in .tmp/dacru)
```

For the full set of commands run `commands`, or read the scripts in
`scripts/` (`env.nu`, `nginx.nu`, `dev.nu`, `stack.nu`, `fed.nu`,
`weather.nu`, `build.nu`, `test.nu`, `app.nu`, `release.nu`, `daily.nu`,
`atlas.nu`, `optics.nu`, `help.nu`, `agent.nu`).

**Plain Cargo works from the workspace root, with an empty env and no
`web/dist`.** `common/build.rs` and `notci/build.rs` bake
`config/regex.toml` themselves and `slepau/chunk/build.rs` resolves the
page template, so nothing the compiler needs comes from the shell any
more (docs/ram.md, T2) — rust-analyzer is green on a fresh clone. What
still wants the env is the *runtime* (`config/dev.toml`) and the *web*
build (Parcel inlines `process.env.REGEX_*`). From a non-nushell (e.g. an
agent's `sh`), wrap commands like this:

**Agents: use the `agent *` commands** — they load the env themselves and
keep output plain (no color, no progress bars) and small: warnings are
dropped, compile errors and full failure details are kept. Every wrapper
ends with a one-line verdict — `check OK (what)`, `test OK (scope)`,
`fmt OK`, `web OK`, `nginx OK`, `guards OK` (that one is four lanes: the
lock scan, the conflict markers, the doc cites, the script parse) — so a quiet transcript is
never a question mark. Pass `--warnings` to `agent check`/`agent test` only
when the task is actually about warnings:

`agent test` (and `test unit`) run `cargo nextest`, not `cargo test` — one
process per test, a hang named then killed at 180 s (`.config/nextest.toml`,
docs/testing.md), then the doctests nextest doesn't run. Install it once:
`curl -LsSf https://get.nexte.st/latest/linux | tar zxf - -C ~/.cargo/bin`.
For a 10 s leash on a suspected wedge, prefix `NEXTEST_PROFILE=probe`.

```sh
nu -c 'source scripts/source.nu; agent check'                       # cargo check --workspace
nu -c 'source scripts/source.nu; agent check kurji'                 # …one package
nu -c 'source scripts/source.nu; agent test'                        # nextest, one process per test
nu -c 'source scripts/source.nu; agent test common'                 # …one package
nu -c 'source scripts/source.nu; agent test talebox first_boot::'   # …one module
nu -c 'source scripts/source.nu; agent fmt'                         # cargo fmt --check
nu -c 'source scripts/source.nu; agent web'                         # production web bundles
nu -c 'source scripts/source.nu; agent nginx'                       # nginx -t on every flavor
nu -c 'source scripts/source.nu; agent guards'                      # every guard recovers (docs/ram.md, G2)
```

They live in `scripts/agent.nu` and are not in `commands`' index — that one
is for the dev. For anything else (dev lanes, e2e, benches), call the dev
wrappers the same way:

```sh
nu -c 'source scripts/source.nu; dev service chunk'  # dev * / test * also work
nu -c 'source scripts/source.nu; test e2e'           # full-stack e2e (see docs/testing.md)
nu -c 'source scripts/source.nu; test matrix'        # floor A of docs/matrix.md, ~11 s
nu -c 'source scripts/source.nu; test app'           # the headless shell lane (docs/app_testing.md)

# Raw cargo compiles fine on its own now; the wrapper is still worth it
# for a plain, small transcript — and `dev`/`test` lanes need the env at
# *runtime* (config/dev.toml), which `load_env_dev` is for:
nu -c 'source scripts/source.nu; load_env_dev; cargo build -p kurji'
```

`test e2e` and `test fed` are the expensive lanes — many minutes, several
real boxes, real nginx. Reach for them only when the change is about
federation or cross-box routing; see [Validation](#validation).

The Talebox app has its own loop (see `app/readme.md`):

```nu
app stack              # nginx + auth + chunk + kurji on :8123, then the app
app stack --bundled    # …running the binary we ship, on Tauri's asset protocol
stack up / stack down  # the throwaway node alone, so both doors share one db
app check              # bridge.test.js + cargo check/fmt/test for app/
```

**`cargo tauri dev` is not the app we ship.** Without a `devUrl` the Tauri CLI
serves the frontend itself, so the webview runs on `http://127.0.0.1:1430`; a
release runs on `tauri://localhost` — different storage origin, no service
workers, `history.pushState` at the webview's discretion. Anything touching
routing, storage or asset resolution must be verified under `--bundled`.

```sh
cargo check -p <service>      # fast type-check of one service (no env needed)
cargo build -p <service>
cargo test -p <service>
cargo fmt                     # respects rustfmt.toml
```

Web (inside `web/`, uses yarn + Parcel):

```sh
yarn watch    # parcel watch --public-url /web
yarn build    # production build, no source maps
```

Agents: assume the user has `dev up` running — its `yarn watch` already
rebuilds on every change, so **don't run `agent web` just to check UI
code**. If the import paths and structure are correct it will build fine,
and if not the user will mention the errors. If you do need a build
(nothing is watching), use `agent web`, or prefix with `FORCE_COLOR=0`
(e.g. `FORCE_COLOR=0 yarn build`) — parcel otherwise colors and redraws
its progress into the transcript.

Note: if a Parcel build fails with a cryptic `hashReferences` error, its
cache is stale — `rm -rf .parcel-cache dist` and build again.

Parcel targets are defined per-app in `web/package.json` (`login`, `auth`,
`chunk`, `talebox`, `emojis`, `samn`, `kurji`, `tavla`, `zarci`, `play`,
`shell`); vreji has no target of its own — it is only ever an island, loaded
by `shell` (`web/common/stores/islands.js`). `web/common/optics/gen/` is
generated and gitignored: run `optics render` once after a fresh clone,
before `build web` or `atlas render`.

## Working with the user

When the user asks for a precise UI edit, make it quick: read the spot,
apply the change, confirm it landed. Don't deliberate at length over
something the user has already decided — a few lines of change does not
need paragraphs upon paragraphs of reasoning.

## Coding Style

**Read `style.md` first** — it is the authoritative, detailed style guide
written for LLM consumption. Key points:

### Rust

- Formatting: **hard tabs** (width 2), max width 90, `blank_lines_upper_bound = 1` (see `rustfmt.toml`).
- Module layout per service: `main.rs` (a shim), `lib.rs`, `serve.rs` (router + boot), `ends.rs` (axum endpoints), `socket.rs` (resource dispatch), `db/` (with `spine.rs` where the service carries a spine — nine carriers, the eight `common::conf::SEALS` among them; vreji keeps one and runs no lane, zarci's sits under `store/` and tavla's under `conversation/`).
- Use workspace dependencies — add versions to the root `Cargo.toml` `[workspace.dependencies]`, then reference with `dep.workspace = true`.
- Common patterns: View/Set/Data structs, `lazy_static` config, `LockedAtomic<T>` for thread-safe state, boxed errors, axum handlers via `axum-macros`.
- Naming: structs PascalCase, functions/modules snake_case, constants SCREAMING_SNAKE, reserved keywords prefixed with `_` (e.g. `_super`, `_type`).

### Frontend (Svelte 4 + TS/JS + SCSS)

- Svelte files PascalCase (`Modal.svelte`), stores suffixed with `$` (`editing_id$`), JS functions camelCase, CSS classes kebab-case/abbreviated (`fc`, `fac`).
- Use Parcel path aliases: `@utils/*`, `@comps/*`, `@stores/*`, `@styles/*`, `@pages/*`, `@deps/*` (mapped to `web/common/`).
- Shared fetch helpers: `fetchE`, `fetchJson` in `web/common/utils/`.

### Cross-cutting

- All IDs are Proquint-encoded — don't introduce UUIDs or numeric public IDs.
- Proquints are separated by underscores `_` — e.g. `losab_barub`, never `losab-barub`.
- Log meaningful events through the vreji integration.
- Serialization differs between debug and release in places — check `style.md` before changing serde attributes.

### User-facing strings (terminal, prompts, ceremonies, UI, EVERY user-facing string)

The tales are the source: `docs/tales/its_alive.md` is the first boot read
aloud, and the gate (`slepau/talebox/src/first_boot.rs`) prints what it says,
line for line. Where a tale covers a string, the tale wins and the code
follows it. Match this voice:

- **Warm, casual, terse.** `Welcome to Talebox!` / `Let's set up your tale :)` / `We're live, have fun!` — friendly, not bureaucratic.
- **"You"/"your", not "this box"/"this node".** The user is a person, not a federated peer. `An admin needs to approve you.`, not `...approve this node.`
- **No crypto/HTTP jargon verbs.** Not `Polling`, `Posting join`, `pinned`. Use `Waiting for`, `Sending`, `saved`.
- **Short imperatives for prompts.** `Passphrase:` / `Type 'got it' to continue:` / `Invite:` — label or verb, nothing more. A password prompt echoes nothing (`first_boot::ask_hidden`) and asks twice.
- **One line for status, not a paragraph.** `Record: signed, epoch 1 — ...` over a narration. Drop internal details (key paths, ports, escrow head ids, bit counts) unless the human must act on them.
- **Domain terms stay where the user meets them.** "Recovery kit", "household" and "the record" are vocabulary the UI uses too; "exit hatch", "pool's heads" are not. ("Placement doc" was the old name for the record and is retired — `docs/family.md`.)
- **Emphasis by capitalization, not length.** `Write it on 2 papers... so... TWICE.` — not a six-line preamble.
- **The ceremony (passphrase, recovery) is the one thing that must not be skimmed.** Cut noise around it, not the ceremony itself.

## The blind rule (bug hunting)

When the task is **finding bugs** (matrix cells, adversarial tests, "does
the system keep its promises"), the test author must NOT read the
implementation. An author who has read `accept_locked` can only re-derive
`accept_locked`; the bugs worth money live in the gap between what the
docs promise and what the code does, and that gap is invisible to anyone
holding both sides.

Hard rules:

- **The contract is**: `docs/*.md` (esp. `family.md` and `replication.md` —
  the design of record for the family plane, built in waves C0–C4, W1–W8,
  F0–F7 on 2026-09-10 → 12 — plus `family_services.md`, `offline.md`),
  `docs/promises.toml`, public API
  signatures/doc-comments, and the test harness helpers. Nothing else. Where
  two docs disagree about who owns what, `family.md` wins (its own rule).
- **Fenced off for the author**: function *bodies* in the crate under
  test, and existing test bodies (they encode implementation knowledge).
- **Enforce it with sub-agents**: spawn a fresh agent with the contract
  and the harness API in its brief and an explicit list of forbidden
  paths. A fresh agent has no memory of the source; the orchestrator who
  has read the source must not author hunt cells itself.
- **The author writes what SHOULD happen** — asserts the promise, not
  the behavior. A failing cell is the deliverable, not a mistake to
  "fix" by weakening the assertion. Never flip an assertion to match
  observed behavior; report it as a finding.
- **Only the fixer reads source.** Once a cell is red, a separate pass
  (separate agent or the orchestrator) reads the implementation, decides
  bug-vs-wrong-expectation with the user, and fixes red-first.
- Findings land in `docs/matrix.md`, as a dated entry in its blind-hunt
  record, either way — a wrong expectation usually means the *doc* lied,
  which is its own bug.

## Gotchas

- **A `rerun-if-changed` on a path that does not exist is a permanent
  tax.** Cargo treats a missing watched path as always-dirty, so the build
  script re-runs on every invocation and its crate — and every dependent —
  rebuilds. `chunk` watched `web/dist/chunk/page.html`, which no dev checkout
  has (dev serves `web/dist_watch`), and that was 21 s per cargo command,
  paid *twice* in a `test` lane (the wrapper's build, then nextest's own):
  `agent test talebox config_audit` took 42 s of which 1 s was tests. Watch
  only what is there, and give the "it may appear later" case a nudge on a
  path you *do* watch (`build web` touches `slepau/chunk/page.placeholder.html`,
  which chunk already watches — and a hand-run `parcel build` therefore needs
  that touch to flip a stale bake).
- **The test binaries are ~160 MB each now** (`target/debug/build/<pkg>/<hash>/out/it-*`,
  no `deps/` on this nightly; ~280 MB before 2026-09-25's `debug = 0` +
  `strip = "debuginfo"` cut the links — the `talebox` bin's own row
  measured 275 → 158 MB): a relink is 15–20 s, so anything that dirties
  `talebox` is felt immediately. That is what made the row above this one
  expensive.
- The stack only works end-to-end with **Nginx + built web files + the running service(s)** all up; a service alone won't serve the UI (`dev up` is all three).
- No `/etc/hosts` entries and no sudo for local dev: the doors are `*.localhost` (loopback by RFC 6761) on port 8000.
- Never hand-edit a rendered nginx config (`.tmp/nginx/<flavor>/`, `out/nginx*`) — change `config/routes.toml` or `config/nginx/parts/` and re-render.
- `keys/`, `out/`, `.tmp/`, `dist/` are gitignored — never commit secrets.
- Release profile has `lto = "thin"`, `debug = 0` and `strip = "symbols"`: no DWARF and no symbol table, so a shipped backtrace names addresses, not frames — the `panicked at file:line:col` line is a static string and prints regardless. Dev is `debug = 0` + `strip = "debuginfo"`: backtraces keep frame names (`.symtab` survives) but lose `at file:line`, and a debugger can no longer step; `CARGO_PROFILE_DEV_DEBUG=2 CARGO_PROFILE_DEV_STRIP=none cargo build …` puts file:line back for one hunt.
- **`target/` grows fast and nothing prunes it.** On this cargo nightly there is no `target/debug/deps/`: each build fingerprint gets a full artifact set under `target/debug/build/<pkg>/<hash>/`, and cargo never collects the stale ones (3160 of them, 40 GB, in two days — talebox alone had 108). `incremental/` accumulates the same way. The batch lanes opt out with `no_incremental` (`env.nu`, sets `CARGO_INCREMENTAL=0`); the dev loop keeps it. When it balloons, `cargo clean` is the only prune — this nightly has no `--gc` or age flag.
- **The dev box is a power-capped battery laptop: a cold workspace build's
  summed unit time varies ×1.2–1.4 run to run, its wall ×1.13–1.22.** The
  55 W package limit (PL1 = PL2, on battery) ties all-core frequency —
  hence every unit's cost — to co-running load and load history: a
  single-thread control is flat (±0.7 %) and useless, a fixed 14-thread
  control swings ×1.25 with no cargo running, temps stay 56–61 °C (the
  cap, not heat), and the state recovers when the box is left idle. Seven
  runs of the same 623–628-unit graph, measured 2026-09-25 at `ad663e4d`
  (`.tmp/audit/timing-variance.md`, raw data `.tmp/audit/exp-294/` — `.tmp/`
  evidence is cited unchecked by design, gitignored and absent in a fresh
  worktree): the slowest ran ×1.40 the fastest in unit time and ×1.22 in
  wall, with every kind moving together (lib rustc ×1.41, build-script runs
  ×1.39, bin links ×1.14) while cargo's unit *order* is identical run to run
  (Spearman ≥0.997) — the machine, not the scheduler. A saving below
  ~30 % is unresolvable in one run; robust with no measurement at all: a
  crate's **presence or absence** in the unit list (a cut is a cut) and
  exact byte sizes.
- **Unit sums are concurrency-dependent** (×2.3 between `-j4` and `-j14`),
  so fix `-j` and report wall beside units. To pin a build number: ≥3
  interleaved A/B runs, matched-unit medians and the ratio of **minima**
  (the noise is one-sided); per-crate matched-unit seconds, not a
  workspace total; a fixed 14-thread control beside every measurement
  (void it if it moves >5 %); the first sample after idle discarded; the
  state line recorded (AC/battery, RAPL limit, all-core MHz, PSI, `-j`);
  and for a ≤5 % claim the incremental step (`--tests`), not a cold total.
- ARM cross-compile/deploy flow is documented in `readme.md` ("For arm").
- Cross-island links should be plain `<a href>` (via `app_href`) — see "Shell & island navigation". `navigate()` *does* swap islands now (the history seam), so this is about middle-click/new-tab and about a link that also works on the app's own door, not about a blank page. `web/lint_islands.js` and `Link`'s dev-time check both print and carry on.
- **Per-IP rate limits are real in dev.** chunk and auth answer one request per 2 s per IP with a burst of 5 (`common::utils::rate_limit`, `slepau/chunk/src/serve.rs`, `slepau/auth/src/serve.rs`; auth has a relaxed 5/s tier for some routes). Scripts that hit the API back-to-back get 429, and a burst of writes into the dacru mount lands slowly — pace loops, or set `RATE_LIMIT_FACTOR=1000` the way the test lanes do.
- Raw `cargo` no longer needs `load_env_dev` to *compile* — build scripts bake the grammar (docs/ram.md, T2). It still needs it to *run* anything that reads `config/dev.toml`, and `build web` still needs `REGEX_*` in the shell for Parcel.
- **`cargo fmt` needs the pinned nightly.** `rustfmt.toml` sets eleven nightly-only options (the hard-tab/width/import-grouping house style). Stable rustfmt doesn't error on them — it warns and formats with the defaults, which reformats the tree. `rust-toolchain.toml` is what keeps everyone on the same one.
- Nushell is not sh: redirect with `out+err> file` / `out+err>| complete`, never `2>&1`; `error make` is the exception path; a `--` is needed before flags meant for a wrapped binary (`dev dacru -- watch ~/notes --every 30`).
- `git worktree remove` refuses a worktree that grew submodule clones (`samn-common/`): `rm -rf <path>` then `git worktree prune`.
- `docs/ui/atlas.md` is generated — `atlas render` after touching routes, stores or links, never by hand.

## Validation

Before considering a change done:

1. `cargo check -p <affected-service>` (or whole workspace) compiles cleanly.
2. `cargo fmt --check` passes.
3. Run relevant tests if the touched crate has them (`agent test <crate>`, or
   `cargo test -p <crate>` for one test — plain cargo runs the suite in one
   process, which is how auth's suite deadlocks at default threads).
4. For web changes, nothing — the user's `dev up` watch is already building
   them; they'll mention any errors. Only build (`agent web`) if asked.
5. For routing changes, `nginx check` passes (`nginx -t` on every flavor).

### Cost-ordered, and stop at the cheapest thing that can fail

Start as narrow as the change and widen only when something below it could
plausibly break. Most edits never need anything past the second row.

| | cost | what it is |
|---|---|---|
| `agent test <crate>` (lib) | seconds | in-tree unit tests; where most assertions live |
| `agent test talebox <module>::` | seconds | one suite of the integration binary — it spawns real processes |
| `agent test talebox` | under a minute | the whole package, one process per test, overlapped |
| `agent test` | ~1 min | everything above, every test binary overlapped by nextest |
| `test matrix` | ~11 s | docs/matrix.md's floor A: in-process nodes under paused time, plus the real client core against real chunk doors |
| **`test fed` / `test e2e` / `test app`** | **many minutes** | full lanes: real boxes behind rendered nginx, real pools, the headless shell |

**Do not run the fed lanes (`test fed`, `test fed --m1`, `fed up`, `test
e2e`, `test app`) unless the change is actually about federation, the wire,
records, cross-box routing, or the shell's offline seams.** They boot
several real boxes with their own nginx and pools, take many minutes, hold
ports, and leave state in `.tmp/`. They are the last gate before a release,
not a feedback loop.

For changes *inside* one slepau, `agent test <crate>` plus the
`tests/it` module that covers the behaviour is the honest gate. (`client` is
the exception: its `conn` half is feature-gated and a `-p client` run skips
it — use the workspace.)
If you believe a fed lane is needed, say why first — and prefer
`test fed --m1`, which stops after M1's acceptance and skips the five
walkthroughs.
