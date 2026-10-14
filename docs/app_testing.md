# The app, end to end — headless seams and real pixels

Status: **lanes 1 and 2 are green (swept 2026-09-16)** — `app_headless`
(`app/src-tauri/src/bin/headless.rs`, cargo feature `headless`), the `test app`
lane in `scripts/test.nu` (with `stack pause-door` / `stack resume-door` as the
airplane-mode primitive), `web/e2e/shell.test.js` (12/12), its weather cousin
`web/e2e/shell_weather.test.js` (7/7, `docs/net_testing.md`), and
`web/e2e/webview.test.js` (3/3). **Lane 3 — pixels — is still a plan**: its
harness exists (`web/e2e/pixels/`, built 2026-09-21) and it asserts almost
nothing — the tavla flows' `drop-middle` checkpoint is the first that fails a
run (2026-09-27). The
webview-engine differences (the asset protocol, `tauri://localhost` storage,
wry's `pushState`) stay outside every lane — only `app run --bundled` on a real
device can speak to them.

Why the lanes exist: the offline work shipped green at every layer — unit
tests, `app check`, `agent web`, clippy — and still arrived broken at the
seams (offline creates missing from the notes list, queued deletes lingering,
kurji hanging on loading, degraded panels reading like error pages). Every
other layer has a headless double (`client_headless`, `stack.nu`,
`bridge.test.js`, `SocketDB`'s injectable `make_socket`); the app shell
(`app/src-tauri`'s `core/`, `commands.rs`, `http.rs`, `protocol.rs`) had none,
and that is exactly where all four bugs lived.

Every lane boots **key first**: `stack up` mints the stack's family (root key
+ signed record) and `test app` exports `TALEBOX_ROOT`/`TALEBOX_RECORD`; no URL
is handed to the shell.

## Lane 1 — `app_headless` + `web/e2e/shell.test.js` (built)

`app_headless` is a `[[bin]]` in `app/src-tauri` behind the `headless` feature,
modeled on `client/src/bin/headless.rs`: JSON lines in on stdin, JSON lines out
on stdout, logs on stderr. `tauri::test`'s `mock_builder()` gives it a real
`AppHandle` over a mock runtime, so the shell's `core/`, `commands.rs` and
`http.rs` run with no window; it replicates `lib.rs::run()` minus the window,
forwards every `talebox://*` event to stdout as a JSON line, and dispatches
`{"cmd": …}` lines (the command and event vocabulary lives in `app/readme.md`,
"Commands and events").

The lane runs `stack up` and drives the shell through the boot and sign-in, the
write, the read while the door is dark, the queued delete, kurji's cached
views, the cached media blob, and the drain on return. Airplane mode is **a
scenario step, not a mock** — `stack pause-door` stops nginx while the services
stay warm (`stack resume-door` brings it back), which is what a phone leaving
wifi sees and what a born-offline record can never exercise. The four bugs
above were reproduced red here first; the lane is green, 12/12.

## Lane 2 — the webview seam, `web/e2e/webview.test.js` (built)

Same stack, same `app_headless`, with the **real webview JS** on top in Node:

    node --test --import ./web/e2e/aliases.mjs web/e2e/webview.test.js

The real `bridge.js` loads as `app/src/bridge.test.js` does, but
`__TAURI__.core.invoke` and `event.listen` are proxied over `app_headless`'s
stdio — tagged stdout lines are command replies, untagged ones events — with
the real `SocketDB` (`web/common/stores/socket.ts`, injectable `make_socket`)
and chunk `store.js` above. Three tests, one walkthrough: **online** (a minted
note reaches the store's `views/notes` and an independent client sees it at
`/chunk/chunks/<id>`), **door dark** (the store's `pending$` says `offline`,
the note journals, and `views/notes` carries it as a preview row within
`SocketDB`'s 15 s), **door returns** (`pending$` reports the drain — count 0,
online, dated — and Node's own `fetch` asks the node's truth again, a second
pair of eyes a request the core carried would not be). `web/e2e/aliases.mjs`
is the resolve hook: `web/package.json`'s alias table into `web/common/`,
project-absolute imports rooted at `web/`, extensionless imports given an
extension, and one shim for `svelte/store`.

What lane 2 still cannot see, named not papered over: everything
webview-engine-specific (`asset://`/`tauri://` asset protocol, storage under
`tauri://localhost`, `pushState` under wry, Android WebView quirks). Node is
not a browser: lane 2 proves the seam logic through real platform-independent
code, and lane 3 / `app run --bundled` owns the engine.

## Lane 3 — pixels: described user flows, screenshots, screen sizes

**Status: the first piece is built (2026-09-21) — and it asserts almost
nothing, except where a walk spells an invariant out.**
`web/e2e/pixels/{shoot.mjs,cdp.mjs}` is a dependency-free harness (Node 22's
`fetch`/`WebSocket` over the system chromium's DevTools protocol; the
Playwright plan was dropped for the ~200-line client). It refuses a room it
could not seed — a precondition, not a layout finding — and otherwise the
measurements are the record. The tavla flows' `drop-middle` checkpoint
(`tavla.mjs`) is the exception: a Delete through the UI must leave the dropped
message gone, the messages after it under the node keys they had, no message
POST or chat completion behind it and no element re-mounted — or the run
fails, naming which half broke. `tavla-chat`'s opened ledger is the second
(the walk's own `ledger_fits`): at every size that draws it, her `.ledger` and
the `<pre>` of her thinking must end inside the `.chat-area` pane — a box that
runs past it fails the run by name (the owner's report, 2026-10-09: *in a chat
on a narrow screen, expanding the reasoning makes the reasoning block overflow
to the right instead of wrapping inside the pane*). The third is the same
walk's ten-picture album (`album_walks_all`, and the `tavla-chat` seed's own
ten pictures — `seed.mjs`'s `many_pngs`, one width each so the box's
content-hash keying mints ten records): a message of ten pictures draws a
four-tile collage and a `+N` (`MediaBand.svelte`'s `COLLAGE_MAX`), and on a
phone a tap on that band must open the *message's* whole album — the walk
reaches the tenth picture, the stage's own bar naming the record it is on at
each step, and the `+N` opens the first picture the collage hid — or the run
fails naming what the walk stopped on (the owner's report, 2026-10-09: *I
should be able to scroll through all of them, even if they're hidden behind a
+6*; the fix, landed unproven in `8900810f`, is
`lib/open_pictures.js::album_of` reading the band's declared `data-album`
instead of the `<img>`s the DOM happened to hold). From the repo root:

    node web/e2e/pixels/shoot.mjs

It builds `web/dist`, raises its own `stack up --services auth,chunk,kurji`
(the librarian is a kurji task now, `docs/lanli.md`: `/kurji/librarian`,
`/kurji/members`) on the stack lane's ports and takes it down even when the run
fails, logs in as
the lane's seeded user, seeds the room through kurji's upload door
(`web/e2e/pixels/seed.mjs` — twelve small generated PNG/text records, nothing
committed, nothing written to a database or spine), and writes, per checkpoint
per size, `.tmp/pixels/<flow>/<checkpoint>-<w>x<h>.png` (defaults 1600x1000,
390x844; `--sizes 1100x800` adds the rail's narrowest width) beside a
`measurements.json`: `scrollWidth` vs `clientWidth` for the page and the
bounding rect, computed type and overflow of every control the checkpoint
names, the tab row in DOM order, the shelf's cards and the controls each
wears, and the correlation bar's own shape — so "`clear` is inside the rail's
box" is a number, not an opinion. `--out` defaults to the **main checkout's**
`.tmp/pixels`, so evidence outlives the worktree that ran it
(`git rev-parse --git-common-dir`).

`--flow play-audio` is the **play room** (`/play/audio`, `web/apps/play/`),
whose server is the one thing in this lane that is not in this repo: the room
dials a Breeze TTS stage straight from the browser, so the flow raises its own
stub (`web/e2e/pixels/stage.mjs` — dependency-free, in process, six fixed
roster rows and one quiet 440 Hz sine for every clip), points the room's own
`stage` field at it, and seeds nothing into the stack. The stub carries the
stage's real roads: every row has its clip's `audio_url`, a filtered roster
(`?q=` and the facet params, with `total` and `facets` back),
`GET /v1/audio/voices/{id}/audio` (WAV bytes, `Range`/`206`, `voice_deleted`),
a create whose `ref_audio` is any container and whose `ref_text` the server
derives when absent, and `POST /v1/audio/music` — the song route the room's
Music page dials, which dawdles ~2 s so its working line is catchable, answers
a 48 kHz stereo WAV or, for `response_format: "json"`, the replay record (the
resolved request, a short ABC score, the token plans, the timing, and the
latents blob the page's reader deliberately drops), and refuses `503
no_yue2_stage` for a style naming `no-stage`. Its checkpoints are `voices`,
`clone`, `advanced`, `answer`, and the music page's `music`, `music-working`,
`music-song`, `music-score` and `music-refusal`, at both sizes (`streaming`, a
`pcm` + `sse` run, is shot where the live window is caught), and the walk
asserts: `row_control_inside` (a
roster row's ▶ is inside that row's box and centred on it),
`voice_names_the_pick` (the composer's voice is a button naming the chosen
voice, not a `<select>` of a thousand rows), `facets_are_the_controls` (the
server's facets are drawn as chips), `search_rides_the_server` (typing asks
`/v1/audio/voices?q=…&facets=1`), `audition_is_the_reference_clip` (a row's ▶
plays its own `audio_url`), `clip_posted_as_recorded` (a dropped WebM/Opus
file travels base64'd, with no `ref_text`), `derived_transcript_shown` (the
created record's ASR words are shown back), `answer_inside` (the answer stays
inside the column that holds it) — plus the room's two pages:
`mode_switch_centred` (the header's Speech/Music switch is a pair centred in
the bar, its centre within 6 px of the bar's, measured while Speech is still
the page showing), `switch_switches` (clicking Music draws `[data-play=music]`,
leaves no `[data-play=tab]`, and the style field, the lyrics editor, the
section readout and Song all sit inside that root), `music_working_state` (a
Song under way: the working line counts seconds and names the cot mode),
`music_player` and `music_licence` (the whole WAV body: a real
`[data-play=player]` over an `<audio src>` with its download, and the record's
own `CC-BY-NC-4.0` sentence), `music_score_shown` (switching
`response_format` to `json` and singing again gives the replay record: the ABC
score's several lines, ≥ 5 timing rows each wearing a `data-stage`, the whole
record's download — and no base64 blob (the latents the reader must drop)
anywhere in the page), `music_refusal`
(a `style` of `no-stage` makes the stub answer `503 no_yue2_stage`, which the
page must name back), and `switch_back` (Speech returns and the music page is
gone) — and `no_overflow` (the document never scrolls sideways) at every one
of them. The failures are collected and thrown once per size, so a red run
still has every picture of that size.

**What lane 3 still owes**, in the order it lands: layout-fact assertions that
fail the run (element visible, bounding boxes don't intersect, the machine's
`--flow kurji-zoom` is the lane's first **gesture** walk: one 3200×2000 picture
landed through kurji's upload door (once per run), and then kurji's lightbox
(`web/apps/kurji/Details.svelte`, over `zoom.js`'s pure view maths) opened the
way a person opens it — by clicking the record's own cell in the library, since
`GET /app/kurji/v/<id>` renders the room *on* that view and never the lightbox
— and driven with the platform's own events: a real `ctrl+wheel` (the road a
Mac's or a Windows precision touchpad's two-finger pinch arrives on), a plain
wheel and a wheel of `deltaY: +4000` that must come back to *exactly* fit, a
real two-finger pinch through `Input.dispatchTouchEvent` (touch emulation is
already on at the phone size; the desk size turns it on for that step and says
so in the log), a real one-pointer drag put down 40px inside the surface's
edge and driven 100px *past* it — the stage's right edge into the inspector's
column at a desk, its foot into the sheet's peek on a phone — where the view
must follow the whole drag, which is `setPointerCapture`'s grip proven rather
than asserted (a lost pointer stalls at the edge; this step caught the
engine's own native image drag eating the road, a real bug, on its first run),
the keys with nothing clicked first (`0` is fit, `ArrowRight`
pans a zoomed picture instead of walking the album, and the double tap / double
click is fit ↔ the ceiling). At every zooming checkpoint one assertion runs:
the picture is zoomed at all, the ceiling `zoom.js` computes — its 1:1, or
`MAX_SCALE` where the fit already enlarges the picture — was never broken, the
view landed where the gesture asked it to, or on the ceiling where the
geometry capped it (a `×1.231` notch must land on `×1.231`; a `×6` pinch past a
`×2.529` stage must land on `×2.529`), and the *painted* picture's own box (the
contain-fit `viewer.js::off_picture` reads, the width and height a person sees)
grew by exactly what the transform's scale says. The ceiling is computed at
every step from the stage's box and the natural size the page *landed* — never
from the upload, because the door's rung answers vary (a stand-in original
under a rung's descriptor reports a quite different natural size from the
artifact's, and so does a legacy artifact answering the ask) and the ceiling
moves with them. Its **red proof** is that same
function run against the un-zoomed page, where it must throw; a run where it
does not fails by name, because every green line above it would be vacuous.
Checkpoints per size — `fit`, `ctrl-wheel`, `wheel-back`, `wheel`, `pan`,
`pinch`, `pinch-ceiling`, `keys-fit`, `keys-ceiling`, `keys-pan` — land as
`.tmp/pixels/kurji-zoom/<checkpoint>-<w>x<h>.png` beside the run's
`measurements.json`, which carries each step's scale, pan, painted box, the
landed natural size and its URL, and the ceiling the app's own maths
computed.

`--flow kurji-audio` and `--flow tavla-audio` are the **family player's two
adoptions** (`web/common/comps/Player.svelte`, `web/e2e/pixels/audio.mjs`).
`kurji-audio` lands its own four-second WAV through kurji's upload door, opens
the record's lightbox, presses the player and shoots the waveform-with-
transport tile; `tavla-audio` reuses the media corpus' `walk-theme.wav`, takes
its length off the player's bound `total`, presses the strip and shoots it.
Both assert the same four facts per size — `player_present` (a real
`[data-play=player]` over a real `<audio src>`, not the browser's own
controls), `transport_works` (a press leaves the element unpaused with a
moving `currentTime`), `clock_reading` (`m:ss / m:ss` off a length that
arrived) and `no_overflow` — the failures collected and thrown once, so a red
run still has the pictures of that size.

**What lane 3 still owes**, in the order it lands: layout-fact assertions that
fail the run (element visible, bounding boxes don't intersect, the machine's
hue/CSS state present, the image decoded, no overlay over the gear's corner),
baselines (screenshots are the record, not a diff, until font/AA drift stops
making that gate cry wolf), and the `test pixels` entry in `scripts/test.nu`.
The planned flows — sign-in, notes, create, offline round trip, kurji,
launcher — run navigate → assert layout facts → screenshot, at 360×800,
768×1024 and 1280×800.

## What each lane can inspect

| layer | how |
|---|---|
| store state | Node-side svelte stores, `get()` |
| bridge traffic | the `invoke` calls log (bridge.test.js pattern) |
| shell events | `talebox://*` forwarded to stdout as JSON lines |
| shell disk | `cache.json`, `media_cache.json`, `deletes.json`, `journal`, `media_blobs/` — real files under the scenario's `TALEBOX_DATA` |
| node truth | ask nginx as a second client (fetch/ws), like core.test.js |

## Loose ends

- **The `talebox://` door's actual delivery is a device pass.** The shell's
  behaviour is cell-tested (`app/src/deeplink.test.js`) and the Rust compiles
  for Android (`cargo tauri android build` links the plugin and the app), but
  nothing here can *tap a link*: install the APK on a phone, open
  `talebox://pair?r=<64-hex>&a=<address>` from a browser (or `adb shell am
  start -a android.intent.action.VIEW -d 'talebox://…'`), and confirm the app
  comes forward and names the family. On Arch, install the package and click a
  `talebox://` link. A custom scheme cannot be verified like an `https` app
  link, so a second app claiming `talebox` may raise a chooser.
- `Event::Reminted` is handled in the app core and emitted as
  `talebox://reminted`, but **no web code listens** — a re-minted create
  strands the editor on the dead id. Pre-existing gap; worth a scenario once
  creates are otherwise green.
- `app/` is its own cargo workspace: validate with plain `cargo check/test/fmt`
  from `app/`, not `agent *` (root workspace only).
