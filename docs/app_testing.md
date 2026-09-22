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
invite's `at` before any scenario runs. **Lane 3 — pixels — has its harness
and still asserts nothing** (`web/e2e/pixels/`, built 2026-09-21:
screenshots and a `measurements.json` by hand, no `test pixels` entry; it
refuses a room it could not seed — a precondition, not a finding), and
the *webview engine* differences (the asset protocol,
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

## Lane 1 — `app_headless` + `web/e2e/shell.test.js` **(built)**

`app_headless` is a `[[bin]]` in `app/src-tauri` behind the `headless`
cargo feature, modeled on `client/src/bin/headless.rs`: JSON lines in on
stdin, JSON lines out on stdout, logs on stderr. `tauri::test`'s
`mock_builder()` gives it a real `AppHandle` over a mock runtime, so the
shell's `core/`, `commands.rs` and `http.rs` run with no window: it
replicates `lib.rs::run()` minus the window, forwards every `talebox://*`
event to stdout as a JSON line, and dispatches `{"cmd": …}` lines (the
command and event vocabulary lives in `app/readme.md`, "Commands and
events").

The lane boots **key first** (`TALEBOX_ROOT` + `TALEBOX_RECORD`), runs
`stack up`, and drives `web/e2e/shell.test.js` — the boot and sign-in, the
write, the read while the door is dark, the queued delete, kurji's cached
views, the cached media blob, and the drain on return — with
`stack pause-door` / `stack resume-door` as the airplane-mode primitive:
services stay warm and only nginx stops, which is what a phone leaving wifi
sees. The four bugs that motivated this doc (`Why`) were each reproduced red
here first; the lane is green, 12/12.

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

**Status: the first piece is built (2026-09-21) — and it asserts nothing.**
`web/e2e/pixels/{shoot.mjs,cdp.mjs}` is a dependency-free harness — Node 22's
`fetch`/`WebSocket` over the system chromium's DevTools protocol, no
lockfile (Playwright, this section's choice while it was a plan, was dropped
for the ~200-line client). It refuses a room it could not seed (the corpus
below is a precondition, not a layout finding) and otherwise asserts nothing.
From the repo root a person types:

    node web/e2e/pixels/shoot.mjs

It builds `web/dist` (the dist the stack lane renders), raises its own
`stack up` on the stack lane's ports and takes it down even when the run
fails, logs in as the lane's seeded user, seeds the room (below), drives the
shell, and writes, per checkpoint per size:

    .tmp/pixels/<flow>/<checkpoint>-<w>x<h>.png     # defaults 1600x1000, 390x844

beside a `measurements.json` — `scrollWidth` vs `clientWidth` for the page
and the bounding rect, computed type and overflow of every control the
checkpoint names (an `<input>`'s `value` included: the rail's name field
reading `library` rather than an empty box is a number here), the tab row
(read in DOM order: each tab's text, whether it is the active one, and
where a link goes — so "the first tab reads `library`, once" is countable),
the shelf's cards (title and the controls each wears — the room's own
view's card has Rename and no Delete), so "`clear` is inside the rail's box"
is a number, not an opinion, plus the correlation bar's own shape (twenty
cell densities, every `tick` with its lift/kept state, the cut's fraction)
so the two families are countable. The `kurji-room` flow shoots `browse`,
`rail`, `typed` and `bar`, then `field` (≤56em) and `shelf`;
`--sizes 1100x800` adds the width where the rail is at
its narrowest, which 1600 alone never tests. **What still does not exist**,
in the order it lands: layout-fact assertions (a lane that fails on
`clear.right > rail.right`), baselines (the pixel-diff question from the
runner below), and the `test pixels` entry in `scripts/test.nu`. Until then:
screenshots and numbers, run by hand.

### What the lane needs, and where its evidence lands (2026-09-22)

**The stack carries the librarian.** The kurji island dials `/lanli/marks`,
`/lanli/members` and `/lanli/stats`, so a stack without lanli answers 502 and
the correlation row is an honest emptiness — `…`, `0 of 0`, a blank axis —
which is a picture of nothing. `shoot.mjs` raises its stack with
`--services auth,chunk,kurji,lanli`. The option and its reasoning live in
`scripts/stack.nu`: lanli is `optional = true` in `config/routes.toml`, the
502 a box without it answers is the documented honest one, and `test e2e` /
`test app` never dial it — so the default stack stays the always-shipped
trio, and a lane that wants the librarian says so once.

**The room has records.** `web/e2e/pixels/seed.mjs` — called by the shoot,
and runnable by hand against any stack — lands the lane's corpus through
kurji's own upload door (`POST /kurji/kurji`, the door a browser's drop
speaks; the arrival is `drop`, so the records are `on_the_counter` and the
room's own view draws them), then waits for lanli's sweep to judge and vectorise
them (`GET /lanli/stats`), and refuses a corpus whose word has no scored
members: the checkpoints after that would show an empty bar and prove
nothing. Nothing is written to a database, a spine or a media folder — if
the door refuses, there are no records and the shoot says so. The bytes are
generated in `seed.mjs` (twelve small PNG/text records, built around the one
word the shoot types), not committed: a corpus you can read beats a blob.
lanli needs no household model for any of it — its built-in static rung
(`smuni/src/embed.rs`) embeds every sweep.

**Evidence outlives the worktree.** The default `--out` resolves to the
**main checkout's** `.tmp/pixels`, not the checkout that ran the shoot:
lane 3 is run by subagents, a subagent's worktree (`.mush/wt/N`) is deleted
when it finishes, and two real runs' PNGs went with theirs. The rule is
`git rev-parse --git-common-dir` — absolute from a worktree, relative from
the main checkout — with `ROOT` standing in when git answers nothing (a
tarball, a detached copy); `--out` still overrides and the PNG paths' shape
is unchanged. The stack's own scratch (`.tmp/pixels/stack`, also under the
main checkout, so a `stack down` from the main checkout reaches a stack a
reaped worktree left behind) and chromium's profile (the run's own checkout:
a per-run lock, not evidence) are explained the same way in `shoot.mjs`'s
header.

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
