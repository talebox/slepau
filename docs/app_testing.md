# The app, end to end — headless seams and real pixels

Status: **lanes 1 and 2 are green (swept 2026-09-16)** — `app_headless`
(`app/src-tauri/src/bin/headless.rs`, feature `headless`), the `test app`
lane in `scripts/test.nu` (with `stack pause-door` / `stack resume-door` as
the airplane-mode primitive): `web/e2e/shell.test.js` (12/12), its weather
cousin `shell_weather.test.js` (7/7, `docs/net_testing.md`), and
`web/e2e/webview.test.js` (3/3) — the real `bridge.js`, chunk `store.js` and
`SocketDB` over the same bin, which is what lets a member-facing claim
("the note is in my list") be asserted where the member looks. Every lane
boots **key first**: `stack up` mints the stack's family (root key + signed
record) and `test app` exports `TALEBOX_ROOT`/`TALEBOX_RECORD`; no URL is
handed to the shell, and the weathered shell takes the shim's road as the
invite's `at` before any scenario runs. **Lane 3 — pixels — is still a
plan**, and the *webview engine* differences (the asset protocol,
`tauri://localhost` storage, wry's `pushState`) stay outside every lane:
only `app run --bundled` on a real device can speak to them. The rest of
this doc is the handoff as written: a next agent should be able to build
lane 3 from here without re-deriving the design.

## Why

The offline work (docs/offline.md) shipped green at every layer — unit
tests, `app check`, `agent web`, clippy — and still arrived broken at the
seams: offline creates didn't show in the notes list, queued deletes didn't
leave the views, kurji hung loading, and the launcher's degraded panels
read like error pages. Each layer was fine alone; nothing exercised the
*joints*, because nothing can drive them without a webview and a hand on
the wifi switch.

The repo's whole testing philosophy is "the real thing, minus the screen"
(docs/testing.md): `client_headless` is the client core minus the webview,
`stack.nu` is real services behind real rendered nginx, `bridge.test.js`
runs the real `bridge.js` under a fake `__TAURI__`, `SocketDB` takes an
injectable `make_socket`. Every layer has a headless double **except the
app shell** — `app/src-tauri`'s `core/`, `commands.rs`, `http.rs`,
`protocol.rs` — which is exactly where all four bugs live.

Three lanes fix that, in order:

1. **Headless seams** — the shell driven like `client_headless`, over the
   real stack, with airplane mode as a scenario step. Catches logic-at-the-
   seams bugs (all four above).
2. **The webview seam** — the *real* `bridge.js`, `SocketDB` and chunk
   `store.js` on top of that same bin, in Node. Catches "the core is right
   but the member's screen is wrong": the store's own values, its offline
   overlays, its honesty store.
3. **Pixels** — described user flows through a real rendered UI, asserting
   layout facts and capturing screenshots at every checkpoint, across
   screen sizes. Catches "gears grayed out", "pill covers the close
   button" — facts no headless lane can see.

## The target architecture

```
[one Node test process]                    [real processes, stack lane :8123]
 real SPA stores (store.js, SocketDB)
 real bridge.js (bridge.test.js's trick)
   └ __TAURI__.invoke/listen ── stdio ──> app_headless
                                           the real Shell: core/,
                                           commands.rs, http.rs, blob_cache
                                             └── ws + http ──> real nginx
                                                                └ auth/chunk/kurji
```

Airplane mode is **a scenario step, not a mock**: the stack's ports are
fixed, so "a box goes dark" = stop nginx, "it returns" = start it again.
The shell's reconnect/backoff/resync/drain machinery runs for real,
mid-session — which a born-offline *record* (the lane's `E2E_DEAD_RECORD`,
a signed record whose box sits at `http://127.0.0.1:1`, core.test.js's
trick) can never exercise.

At every step the harness has eyes on every layer:

| layer | how to inspect |
|---|---|
| store state | Node-side svelte stores, `get()` |
| bridge traffic | the `invoke` calls log (bridge.test.js pattern) |
| shell events | `talebox://*` forwarded to stdout as JSON lines |
| shell disk | `cache.json`, `media_cache.json`, `deletes.json`, `journal`, `media_blobs/` — real files under the scenario's `TALEBOX_DATA` |
| node truth | ask nginx as a second client (fetch/ws), like core.test.js |

## Lane 1 — `app_headless` + `web/e2e/shell.test.js`

### The binary

A `[[bin]]` in `app/src-tauri` (e.g. `src/bin/headless.rs`) behind a cargo
feature, modeled on `client/src/bin/headless.rs`: JSON lines in on stdin,
JSON lines out on stdout, logs on stderr.

```toml
# app/src-tauri/Cargo.toml
[features]
headless = ["tauri/test"]

[[bin]]
name = "app_headless"
required-features = ["headless"]
```

`tauri::test` (the crate's own `test` feature) provides `mock_builder()` —
a **real `AppHandle`** over a mock runtime: `manage`/`state` work, `emit`/
`listen` work, no window, no display server needed. Verified: tauri = "2"
in `app/Cargo.toml`.

The bin replicates `lib.rs::run()`'s setup *minus the window* (read
`lib.rs` — it's short):

1. `rustls::crypto::ring::default_provider().install_default()`
2. `Shell::open(TALEBOX_DATA)`, `app.manage(shell)`
3. `shell.start(&handle).await`, spawn `core::flush_loop`
4. `handle.listen(…)` on every event in the table below, forwarding each
   to stdout as `{"event": <name>, ...payload}`
5. read stdin lines, dispatch commands

Commands are plain functions — call them directly with
`app.state::<Arc<Shell>>()` (a `State` comes from any `Manager`), no IPC
layer needed:

```jsonc
// in (one JSON object per line)
{"cmd":"socket_send","stream":"/chunk/stream","text":"{\"resource\":\"views/notes\",\"id\":1}"}
{"cmd":"http_fetch","method":"DELETE","url":"/chunk/chunks","body":"[\"babab_dabab\"]"}
{"cmd":"front_door","method":"GET","path":"/kurji/babab_babab_babab_babab?max=500"}  // → status + content-type + byte count (+ x-talebox-cached)
{"cmd":"family_set","spec":"<64 hex or the invite blob>"}  // first run, key first
{"cmd":"pending"} {"cmd":"cached","resource":"views/notes"} {"cmd":"logout"} {"cmd":"quit"}

// out — command replies, plus every talebox:// event as it fires
{"event":"socket","stream":"/chunk/stream","text":"…"}
{"event":"pending","count":1,"resources":["chunks/…/value"],"state":"offline"}
{"event":"status","state":"online"}  // acked / refused / reminted likewise
```

The event names live in `core/mod.rs`: `talebox://socket|status|pending|acked|
refused|reminted` (payload shapes documented in `app/readme.md`,
"Commands and events").

**Gotcha — `front_door` can't be called headless as-is**: it takes a
`UriSchemeContext` only tauri constructs. Split it: keep the thin protocol
handler, move the dispatch (`is_node_path` → `from_node` / `from_bundle`)
into a function taking `(app, method, path, query, headers, body)` that
both the handler and the headless bin call. `from_bundle` reads the
embedded dist; for the headless build the node paths are what matters —
`from_bundle` may answer "not carried headless" if the dist isn't there.

### The test file

`web/e2e/shell.test.js`, driven by a new `test app` lane in
`scripts/test.nu` shaped exactly like `test e2e` (read it at line ~53):
build `app_headless`, `stack up`, export env, run files **one at a time**,
always tear down. Spawn/kill discipline and the process registry pattern
are in `web/e2e/core.test.js` — copy them (a failing test must fail, not
hang on an orphaned child).

New env the lane must export: the binary path (`E2E_APP_BIN`), the stack's
family (`TALEBOX_ROOT` + `TALEBOX_RECORD`, F5; `TALEBOX_DIRECTORY=0` keeps
the boot hermetic, and a second pair of eyes gets `E2E_BASE` /
`E2E_BASE_WS` from `test e2e`'s shape, plus `E2E_USER`/`E2E_PASS`). The lane also needs
**nginx stop/start as primitives** (for airplane mode) — `stack.nu` already
knows the pid files; expose `stack pause-door` / `stack resume-door` or
just kill/respawn nginx by pid from the test via a helper the lane passes
in env. (docs/net_testing.md generalizes this primitive into per-link
*weather* — slow/silent/flapping doors, not just dark ones; if that shim
lands first, use it here instead of building stop/start twice.) Services keep running; only the door goes dark — that's exactly
what a phone leaving wifi sees (connection refused), and it keeps the
services' DBs warm.

### The first scenarios: today's four bugs, red first

Write these to **fail against current code**, then fix the code against
them. Reproduce before repairing.

| # | scenario | assertion that is red today |
|---|---|---|
| 0 | **key first (F5)**: boot from `TALEBOX_ROOT` + `TALEBOX_RECORD`, no URL; a fresh install takes the typed key through `family_set` and signs in | the boot reports the lane's family root and a spoken name; the typed key boots and logs in |
| 1 | online: login, create a note, read `views/notes`; **door dark**; `socket_send` a create (`chunks/<minted>/value`, no base — the shell's whole-value door; `store.js` makes a note with a field patch now, which lane 2 drives); read `views/notes` again | the reply is served (not an error/timeout) **and contains the minted id** with a preview row |
| 2 | door dark; `http_fetch` DELETE `/chunk/chunks` `[id]` | reply is 202 `{queued:true}`; a `{"resource":"chunks"}` **socket event arrives on stdout**; the next `views/notes` read **lacks the id**; `pending` counts it |
| 3 | online: let kurji's stream answer `views/…` once; door dark; read the same view over `/kurji/stream` | answers last-known from `media_cache.json` — **within the socket timeout**, not a hang |
| 4 | online: `front_door` GET media bytes; door dark; same GET | 200 with `x-talebox-cached: 1` from the blob LRU |
| 5 | door returns | journal drains **then** deletes drain (order pinned); resync runs (`views/notes` re-cached); `pending` → `ok`; the node really lost the deleted id (ask nginx directly) |

Diagnosis notes for whoever builds these — verified this session, so start
here, not from scratch:

- The cache fallback in `commands.rs::read()` only fires when the failure
  reason is *exactly* one of `unreachable()`'s strings: `"Offline"`,
  `"Signed out"`, `"Request timed out"`, `"Core stopped"`, `"No family set
  up yet"`. `client/src/conn.rs` answers `"Offline"` from `offline_wait`
  and `"Request timed out"` from `timed_out` — but check
  what a request racing the **`Connecting`** state gets: if it queues
  against a session that never opens, the webview sees a 15 s `SocketDB`
  timeout per view read ("media stuck loading" smells like this, and so
  would "creates don't show": the read never falls back to the overlay).
  This is the prime suspect for bugs 1–3 and the first thing scenario 1
  will tell us.
- The overlay itself (`Shell::cached_notes`, `without_deleted`,
  `search_cached`) has unit tests and is believed right; the suspect is
  the *path to it*, not the logic.
- Bug 2's ping (`{"resource":"chunks"}`) is emitted by
  `http::queue_deletes` — scenario 2 checks it actually reaches stdout
  (i.e. the webview), because `store.js` only re-requests views on that
  ping.
- `views/notes` rows are `ChunkView` with `ViewType::Notes`: `{id,
  modified, value (10-line/200-char preview), access?, staged?}` — the
  overlay synthesizes `{id, modified, value}`, which the Views page eats.

## Lane 2 — the webview seam, `web/e2e/webview.test.js` **(built)**

Same stack, same `app_headless` — now with the **real webview JS** on top,
in Node. `test app` runs it after lane 1, over the same stack and the same
door (one teardown for the whole lane):

    node --test --import ./web/e2e/aliases.mjs web/e2e/webview.test.js

- The real `bridge.js` is loaded exactly as `app/src/bridge.test.js` does
  (`new Function(readFileSync(...))`, fake globals) — but instead of
  canned `invoke` answers, **`__TAURI__.core.invoke` and `event.listen`
  are proxied over `app_headless`'s stdio**. `event.listen("talebox://socket")`
  receives the bin's `{"event":"socket",…}` stdout lines as Tauri
  payloads; `invoke("socket_send")` writes a
  `{"cmd":"socket_send",…}` line. Tagged stdout lines are command
  replies, untagged ones are events.
- On top of that, real `SocketDB` (`web/common/stores/socket.ts` — already
  Node-safe, injectable `make_socket`) and the real chunk `store.js`.
  `@stores/bridge.ts` is imported *after* `bridge.js` has run, so its
  `make_socket` is the bridge's.

Three tests, one walkthrough:

1. **online** — `actions.chunks.new` mints a note through the store, the
   node acks it, the store's `views/notes` lists it, and an independent
   client sees it at `/chunk/chunks/<id>`;
2. **door dark** — the store's own `pending$` says `offline`, `new`
   journals a second note, and the store's `views/notes` carries it as a
   preview row within `SocketDB`'s 15 s, not as a blank list;
3. **door returns** — `pending$` reports the drain (count 0, online,
   dated), the store re-asks its views and still holds the note, and the
   node's truth is asked again by an independent client (Node's *own*
   `fetch`: the bridge patched the global one, and a request the core
   carried would not be a second pair of eyes).

`web/e2e/aliases.mjs` is the tiny Node resolve hook this section used to
promise (`node --import`): it maps `web/package.json`'s alias table into
`web/common/`, roots project-absolute imports (`/common/utils/utils`) at
`web/`, and gives extensionless imports an extension (`.ts`, then `.js`,
`.mjs`) — plus one shim for `svelte/store`, whose `Writable` type
`notifications.ts` imports in a value position that Node's type stripping
keeps and the runtime can't link. It lives in `web/e2e/`; the unit-test
convention (dependency-free modules) stays as it is.

**What lane 2 still cannot see** (kept named, not papered over): everything
webview-engine-specific — the `asset://`/`tauri://` asset protocol, storage
under `tauri://localhost`, `pushState` under wry, the Android WebView's
quirks. Node is not a browser: lane 2 proves the *seam logic* through real
platform-independent code, and lane 3 / `app run --bundled` owns the
engine.

## Lane 3 — pixels: described user flows, screenshots, screen sizes

### Tool choice (decided, with reasoning)

**Playwright, against a real browser, with the bridge injected.** Not
tauri-driver/WebDriver as the primary lane:

- WebKitWebDriver (Linux's tauri-driver backend) is flaky, versions drift
  with webkit2gtk, and it can't do device-size emulation or first-class
  screenshots the way Playwright does.
- Every pixel the app draws is drawn by the SPAs — the shell contributes
  no chrome of its own. So a browser rendering the same bundles, with a
  real `window.__talebox__` injected before boot
  (`context.addInitScript`), *is* the app's visual truth: `in_app` is
  true, the machine hue channel, launcher honesty, offline overlays all
  behave as in the shell.
- The injected bridge proxies to **the same `app_headless`** over a local
  WebSocket shim (Playwright pages can't reach stdio; a ~50-line
  `ws`-to-stdio adapter in the test runner bridges it). Real shell logic,
  real node, real pixels.

What this deliberately does not cover: webview-engine differences (asset
protocol, `tauri://localhost` storage origin, wry quirks). That stays with
`app run --bundled` manual passes — or a later, thin tauri-driver smoke
(phase 4) if those ever bite again. Name that gap in the doc's known-gaps
when built; don't pretend the browser is wry.

### Flows, checkpoints, sizes

Each flow is a named script: navigate → **assert layout facts** → screenshot.
Screenshots at every checkpoint, the whole matrix of sizes:

| viewport | stands for |
|---|---|
| 360×800 | phone (the point of the app) |
| 768×1024 | tablet |
| 1280×800 | desktop |

Flows (initial set — grow as bugs teach us):

1. **Sign-in** — login page, wrong pass (error visible), right pass, land
   on home.
2. **Notes** — list renders rows; open a note (takeover); the editor's
   close button is visible and **unobscured**; edit, save tick; close.
3. **Create** — new note opens in editor; appears in list.
4. **Offline round trip** — door dark (the harness owns nginx): the
   machine takes the hue (serration/pip has the `safety` class), **no
   element overlaps the editor's close button**, launcher shows the words
   (queue count / sign-in); create + delete offline, list reflects both;
   door returns, queue drains, hue clears.
5. **kurji** — grid renders; viewer opens; offline: previously seen photo
   still renders (no infinite spinner — assert the img actually loaded,
   `naturalWidth > 0`).
6. **Launcher / home** — gears legible in both themes; degraded panels
   offline say *offline*, not alarm ("can't tell whether your data is
   safe" must not be the offline face — that's a copy bug lane 3 pins).

Assertions come in two kinds, and the split matters:

- **Layout facts** (the gate): element visible, bounding boxes don't
  intersect, CSS state present (`.safe`, hue vars), image decoded, no
  overlay over the corner the gear owns (docs/ui/chrome.md's "notch
  discipline" — the original pill bug is literally
  `intersects(pill, close_button)`, assertable). These fail the build.
- **Screenshots** (the record): captured per checkpoint per viewport into
  `.tmp/pixels/<flow>/<checkpoint>-<w>x<h>.png`, kept as artifacts for a
  human eye. **Not** pixel-diffed against committed baselines at first —
  font/AA drift across machines makes that gate cry wolf; revisit once the
  lane is stable (pixelmatch + per-machine baselines is the known path).

### Runner

`test pixels` in `scripts/test.nu`: stack up, `agent web`-fresh bundles
served the way the stack serves them, `app_headless` + ws shim up,
`node --test web/e2e/pixels/*.test.js` (or Playwright's own runner —
builder's choice; keep the one-file-at-a-time discipline either way),
teardown. Playwright + browsers is a dev-machine dependency (`yarn add -D
@playwright/test` under `web/`, `npx playwright install chromium` — one
browser is enough to start).

## Build order and effort

| step | what | size |
|---|---|---|
| 1 | `front_door` split (headless-callable dispatch) | small refactor |
| 2 | `app_headless` bin | ~300 lines, mirrors `client_headless` |
| 3 | `test app` lane + nginx pause/resume primitive | scripts only |
| 4 | `shell.test.js` scenarios 1–5 (red first) | the real work; **fix the bugs against them** |
| 5 | alias resolve hook + `webview.test.js` | **built** — `web/e2e/{aliases.mjs,webview.test.js}`, 3/3 inside `test app` |
| 6 | ws-to-stdio shim + Playwright + flows 1–4 | medium |
| 7 | flows 5–6, size matrix, artifact upload | incremental |

Steps 1–4 are one coherent PR and pay for themselves immediately (the four
bugs get fixed against red tests). 5 and 6 are independent of each other
after 4.

## Facts verified during this analysis (trust these, skip re-deriving)

- `mint_id()` in `web/apps/chunk/store.js` matches the vendored
  proquint-rs exactly (tables `bdfghjklmnprstvz`/`aiou`, 4-2-4-2-4 bit
  order, `u32` = `hi_u16 _ lo_u16`); chunk's `ChunkId` is `Proquint<u32>`.
  Client-minted ids parse server-side.
- Chunk mounts `PUT/DELETE /chunks`, `POST /search` (`chunk/src/serve.rs`);
  with nginx's prefix these are `/chunk/chunks`, `/chunk/search` — the
  hardcoded intercepts in `app/src-tauri/src/http.rs` are right, and dacru
  already deletes at the same door.
- `Event::Reminted` is handled in the app core (cache follows the id) and
  emitted as `talebox://reminted`, but **no web code listens** — a
  re-minted create strands the editor on the dead id. Pre-existing gap;
  worth a scenario once creates are otherwise green.
- The stack lane: ports 4121/4122/4123, nginx :8123, host
  `chunk.localhost`, `RATE_LIMIT_FACTOR=1000`, first register mints the
  super — all in docs/testing.md and `scripts/{stack,test}.nu`.
- `app/` is its own cargo workspace: validate with plain `cargo
  check/test/fmt` from `app/`, **not** `agent *` (root workspace
  only). `nu -c 'source scripts/source.nu; …'` must run from the repo
  root.
- The shell's remaining clippy warnings (`http.rs:126/168/704`,
  `protocol.rs:90`) predate the offline work; the offline code is
  clippy-clean.
