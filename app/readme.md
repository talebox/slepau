# The Talebox app — Tauri 2 shell

The webview renders the Svelte bundles that already exist. **All network
belongs to the core** (`client/`), which lives on the Rust side of the IPC:
writes land in a journal first, always, and online is just a journal that
drains instantly.

```
app/
	Cargo.toml            its own cargo workspace (the root one `exclude`s us)
	src/                  the shell's own screen — plain HTML/JS, no build step
		index.html          first run: family key → login → done
		shell.js            …and nothing else it doesn't need
		shell.css
		bridge.js           window.__talebox__, injected as a Tauri init script
		bridge.test.js      …and its suite (node --test, run by `app check`)
	src-tauri/
		Cargo.toml
		build.rs            assembles app/dist from app/src (see "app/dist")
		tauri.conf.json
		Info.ios.plist      iOS-only keys, merged into the generated Info.plist
		capabilities/       core:default, for the one window
		icons/              rendered by `optics render`, gitignored — see "Icons"
		src/lib.rs          run(): state, window, commands, event pump
		src/main.rs         the desktop entry
		src/core/mod.rs     Shell state: caches, views, pending, events
		src/core/family.rs  the key: store, boot ladder, active family, target
		src/core/paths.rs   where a family's leaves live
		src/commands.rs     what the webview may ask for
		src/http.rs         the transport behind the bridge's fetch (the family's
		                    dial plan), and the uploader that drains queued
		                    photos over it
		src/protocol.rs     the front door: tauri://localhost, routed the way
		                    nginx routes (see "The front door")
		src/blob_cache.rs   viewed media bytes, a capped disk LRU (docs/offline.md)
		src/media_origin.rs element media's own road: a loopback HTTP origin that
		                    streams instead of buffering (see "The front door")
		src/notify.rs       notices: a projection of the views, budgeted and
		                    spoken locally (docs/notifications.md)
		src/wake.rs         the doorbell: what a push rings for, and the one look
		                    at the views it composes from (docs/notifications.md)
		src/tray/           the tray, and why a close is a hide — desktop only
		  mod.rs            the policy: stands? then a close hides
		  icon.rs           the icon, resampled small and rounded off
		  sni.rs            Linux: StatusNotifierItem + dbusmenu, ours (ksni)
		  native.rs         macOS/Windows: Tauri's own tray
		src/bin/headless.rs app_headless — the shell minus the webview, for
		                    `test app` (docs/app_testing.md); behind the
		                    `headless` feature
	dist/                 generated, gitignored
```

`app/` is deliberately **not** a member of the root workspace: otherwise every
service's `cargo check` would grow GTK/webkit system deps and mobile targets.
It consumes `client/` by path; the seam between them is pure Rust.

## What a human has to install

Everything below is also written at the top of `scripts/app.nu`, which is
where the commands live.

### Linux desktop (the dev loop, and the target that's actually tested)

```sh
cargo install tauri-cli --version '^2'    # provides `cargo tauri`
# node is already here for the web build; `app check` uses it for bridge.test.js
# Arch:
sudo pacman -S webkit2gtk-4.1 libsoup3 gtk3 librsvg patchelf pkgconf
# Debian/Ubuntu:
sudo apt install libwebkit2gtk-4.1-dev libsoup-3.0-dev libgtk-3-dev \
                 librsvg2-dev patchelf pkg-config build-essential
```

A missing webkit2gtk shows up as a `pkg-config` failure while `cargo check`
builds the `webkit2gtk`/`soup3` crates — it is a system dependency, not a
cargo one, and nothing in `app/` can paper over it.

Video in the webview is GStreamer (WebKitGTK's player), so the runtime
plugins are a system dependency too — without them `appsink` doesn't exist
and playback dies before any code in this repo runs:

```sh
# Arch:
sudo pacman -S gst-plugins-base gst-plugins-good gst-plugins-bad gst-libav
# Debian/Ubuntu (for anyone running the binary off-Arch):
sudo apt install gstreamer1.0-plugins-good gstreamer1.0-plugins-bad \
                 gstreamer1.0-libav gstreamer1.0-gl
```

Installing the app from the household repo (below) pulls the Arch set in
automatically — declaring these is the point of packaging over a bare
binary.

TLS is rustls with **ring** (no OpenSSL, no cmake): the same provider
`client`'s tokio-rustls picks, installed once in `run()`.

### Installing it (Arch)

The household's box is the package repository — the release lane wraps the
built binary into a `.pkg.tar.zst` with `app/pkg/PKGBUILD` and serves a
`repo-add` repo from the channel head (`docs/talebox_release.md`, "The
household's pacman repo"). On a member's box, with the household's door for
`<home>`:

```ini
# /etc/pacman.conf
[talebox]
SigLevel = Never
Server = https://<home>/release/arch
```

`sudo pacman -Sy talebox-app` installs it; from then on the app updates on
a normal `pacman -Syu`, GStreamer runtime included as real dependencies.

The `SigLevel` line is not decoration: without it the stanza inherits
Arch's `Required DatabaseOptional`, pacman asks the node for a
`.pkg.tar.zst.sig` this repo has never had, and every upgrade ends in
`failed to commit transaction`. The repo is unsigned on purpose — TLS plus
the root-signed head (`docs/talebox_release.md`).

### Android (the second target — the phone is the itch)

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi \
                  i686-linux-android x86_64-linux-android
export ANDROID_HOME=~/Android/Sdk
export NDK_HOME=$ANDROID_HOME/ndk/<version>
export JAVA_HOME=<a JDK 17+>          # the Android Gradle Plugin needs it
cd app/src-tauri && cargo tauri android init   # once; writes gen/ (gitignored)
```

Signing a release APK/AAB — `app android` writes these into
`app/src-tauri/gen/android/keystore.properties` (gitignored) when they're set,
and says so out loud when they aren't:

| Variable | What |
|---|---|
| `TALEBOX_KEYSTORE` | path to the `.jks`/`.keystore` |
| `TALEBOX_KEYSTORE_PASS` | its password |
| `TALEBOX_KEY_ALIAS` | the key alias inside it |
| `TALEBOX_KEY_PASS` | the key's password (defaults to the keystore's) |

Without a keystore you get an unsigned build, which is fine for a phone you
own: `app android --debug` produces a sideloadable APK.

**The manifest also says the app can live on a television**
(`app/src-tauri/gen/android/app/src/main/AndroidManifest.xml`, tracked — the
`gen/android` tree is committed because every file in it carries a real fix,
and `tauri android init` would regenerate it from the CLI's own template and
lose them). Android reads `android.hardware.touchscreen` as **required by
default**, so a leanback device filtered the app out before it ran: Play called
the television unsupported and a sideloaded APK was installed and invisible.
Three declarations answer it, all `required="false"` so the phone's install is
untouched: `android.hardware.touchscreen` and `android.hardware.faketouch` (the
pair a TV-compatible app declares), and `android.software.leanback` (a shape we
*can* wear — `true` would hide the app from every phone in the house).

**The launch activity carries a second filter.** A leanback launcher lists only
activities with `android.intent.category.LEANBACK_LAUNCHER`, so `MainActivity`
has that beside its `LAUNCHER` filter: one activity, one APK, and a phone's
launcher never sees the TV category. That row draws `android:banner` —
320×180 at `drawable-xhdpi` (160×90dp), the size a TV home row asks for —
rendered by `optics render` from the same mark as the launcher icon
(`scripts/optics.nu`'s `tv_banner`, the `Talebox` glyph and name on the house's
ground) and gitignored like every other raster, so a glyph change is still one
svg, one command, one commit.

### The scanner, and the Google code it ships

The first screen's Scan button is the app's own camera: `QrScanActivity.kt`
binds a CameraX preview to its lifecycle and feeds frames to ML Kit's
**bundled** barcode detector (`com.google.mlkit:barcode-scanning`, reached
through `Scanner.kt` and `commands::scan`). "Bundled" means the model is
linked into the APK at build time — `assets/mlkit_barcode_models/*.tflite`
(881 KB) and `lib/arm64-v8a/libbarhopper_v3.so` (4.7 MB) in the debug APK —
and inference runs on-device. **No Google Play services *app* is needed at
runtime**, unlike the `play-services-code-scanner` road this replaced, which
asked the phone's Play services to run the scan on the far side of an Intent.

Bundled ML Kit is still **Google code**, and the resolved graph names these
libraries, which ship inside the APK (they are not services the device must
have):

| artifact | version |
|---|---|
| `com.google.android.gms:play-services-basement` | 18.4.0 |
| `com.google.android.gms:play-services-mlkit-barcode-scanning` | 18.3.1 |
| `com.google.android.gms:play-services-base` | 18.5.0 |
| `com.google.android.gms:play-services-tasks` | 18.2.0 |
| `com.google.firebase:firebase-components` | 16.1.0 |
| `com.google.firebase:firebase-annotations` | 16.0.0 |
| `com.google.firebase:firebase-encoders` | 16.1.0 |
| `com.google.firebase:firebase-encoders-json` | 17.1.0 |

together with `com.google.android.datatransport:transport-{api,backend-cct,
runtime}` and `com.google.android.odml:image:1.0.0-beta1`. In the built debug
APK that is 3,271,433 bytes of dex under `com.google.android.gms` and 63,283
under `com.google.firebase` — against 2,350,611 and 63,396 in the
`play-services-code-scanner` build, so the Google *dex* barely moved.

An `exclude(group = "com.google.android.gms")` was tried and **does not
build**: ML Kit's own public API (`com.google.mlkit.vision.barcode.
BarcodeScanning`, `BarcodeScanner`, `BarcodeScannerOptions`) lives in the
`play-services-mlkit-barcode-scanning` artifact, and `BarcodeScanner.
process()` returns `com.google.android.gms.tasks.Task` — the classes we call
*are* the excluded ones, so there is no subset to drop. This is the one place
the app takes Google code, and the owner knows.

## Commands

```nu
source scripts/source.nu

build web            # the canonical prod bundles, into web/dist
app_dist             # assemble app/dist (shell + bundles, at the right URLs)
app run              # build web + app_dist + cargo tauri dev, on the front door
app run --family <64 hex> --record <doc.json> --data .tmp/app
app run --dev-server # the CLI's :1430 server instead (no node paths)
app run --bundled    # build a real binary and run *that* (asset protocol)
stack up / stack down  # the throwaway box: auth + chunk + kurji + nginx :8123
                     # …and its family (root key + signed record)
app build            # release binary; `release publish` wraps it
                     # into a pacman package (app/pkg/PKGBUILD)
app android          # APK; --debug for an unsigned sideload
app keystore         # the family's Android signing keystore — once, ever
app check            # bridge.test.js + cargo check + fmt --check + test
```

Plain cargo works too, from `app/src-tauri`: `cargo check`, `cargo fmt`,
`cargo test`. Unlike the services, the app needs **no** `REGEX_*` env — it
doesn't compile `common`.

## app/dist, and the `--public-url /web` spike

Tauri embeds `frontendDist` **at compile time** (a missing directory is a hard
panic inside `generate_context!`), and `**/dist/**` is gitignored. So:

- `src-tauri/build.rs` copies `app/src/*` → `app/dist/*`. That's what makes a
  bare `cargo check` work in a fresh clone, and it only copies files whose
  contents changed so cargo doesn't rebuild forever.
- `app_dist` (nushell) adds the Parcel output. Parcel builds with
  `--public-url /web`, so every asset is referenced absolutely as
  `/web/<app>/…`, and each app reads its router basepath off the path it is
  served under (`globalThis.PREFIX`, set by an inline script in its html — see
  `web/common/utils/base.test.js` for why it can't be a hostname guess). The
  bundles are therefore mirrored into the same URL layout nginx serves — the
  front-door layout `scripts/nginx.nu` renders from `config/routes.toml`:

	| URL | File |
	|---|---|
	| `/` (and anything unknown) | the shell's own screen |
	| `/app`, `/app/…` | `web/dist/shell/shell.html` — the machine, islands and all |
	| `/chunk/` (and `/chunk`) | `web/dist/chunk/home.html` — the guest face |
	| `/login` | `web/dist/login/index.html` |
	| `/web/…` | `web/dist/…` (every hashed asset, untouched) |

	The old member doors (`/chunk/app`, `/auth/app`, `/kurji/app`…) are
	deliberately *not* in that table: they are the node's paths, and the node
	answers each with a `302` into the shell (`/app/<name>`, above) which
	`protocol.rs` resolves — the bundle holds no page for them.

	**`/app` is where the app lands**, once there's a node and a token — the
	same front door a browser gets, with chunk and kurji as islands inside it
	rather than doors of their own. Their standalone pages stay embedded: they
	are what `?path=` and an old link still resolve to.

	Tauri's asset resolution falls back `path` → `path.html` →
	`path/index.html` → `index.html`, which is why `/app` resolves and why any
	path we don't serve lands on the shell's screen instead of a blank 404. The
	honesty widget's "Signed out — tap to sync" goes to
	`/login`, and the shell's screen shows the sign-in form when it's opened
	there — never a redirect back in, or a stale token would bounce the app
	between the two forever.

	**This table is a hand copy of `config/routes.toml`, and that is the bug
	under most of what goes wrong here.** In a browser one file decides which
	paths are pages, which are assets and which belong to a service;
	`scripts/nginx.nu` renders it and nginx serves it. The app has no nginx, so
	`app_dist` and `protocol.rs` restate the same table by hand — the one place
	in the tree where routing lives twice. Everything the two copies disagree
	about shows up as a puzzle:

	- a page we *don't* embed (vreji, samn, zarci, and auth and kurji until
	  they are islands) arrives from the node referring to the node's assets,
	  and in the dev lane those aren't even the same files — nginx serves
	  `web/dist_watch`, the binary embeds `web/dist`, so the hashes differ.
	  The bundle answers `index.html` to the miss and the webview gets HTML
	  where it expected a module: `SyntaxError: Unexpected token '<'`;
	- ~~`PAGES` in `protocol.rs` lists `/auth/app` and `/kurji/app` as ours
	  while `app_dist` embeds neither~~ — fixed: `PAGES` is the table's
	  `[front].public` (chunk today) and `app_dist` holds exactly those homes,
	  so the old member doors fall through to the node's `302` and the shell.

	That class shrinks as the islands land (`docs/ui/plan.md`): when every
	app is an island the binary embeds essentially one page, and the two copies
	have little left to disagree about. The fix, once that settles, is to read
	`config/routes.toml` here too — one table, both doors. Until then, treat
	the app lane as the release gate it is rather than a feedback loop.

- **`app_dist` has to run before cargo.** `build.rs` declares `../dist` as a
  `rerun-if-changed` input, so a reassembled bundle does rebuild the crate —
  but a bundle assembled *after* the build is still the old one inside the
  binary.

## The front door

`src-tauri/src/protocol.rs` **replaces** Tauri's `tauri://localhost` handler.
Tauri registers its own only when the app hasn't (`manager/webview.rs`), so
registering `tauri` is all it takes to own every request the webview makes,
and to route the same table nginx does:

| Request | Answered by |
|---|---|
| `/<svc>/…` for every slepau `config/routes.toml` lists — the relay (lasna) excepted — and the node's own `/release/…` | the node, over `client`'s HTTP client, with the core's cookie |
| …minus `/chunk` and `/chunk/`, the guest face `routing::PAGES` names | the embedded bundle — the one home `app_dist` holds |
| everything else | the embedded bundle, resolved exactly as before |

The old member doors are the node's too (`/<svc>/app…`): it answers `302` →
`/app/<svc>…`, and since a custom scheme handler's answer is delivered rather
than followed, the door resolves that hop into the bundle itself
(`bundle_redirect`).

The reason it lives here and not in the bridge is that **an element load is
not a `fetch`**. `<img src="/kurji/…">` never reaches `globalThis.fetch`, and
neither does `srcset`, `<source>`, `<video poster>`, `<audio src>`,
`<object data>`, a CSS `background-image: url(…)`, a `<a download>` click,
`EventSource`, an XHR, or a `Request` object the fetch patch deliberately
declines to touch. Patching each of those is a list to keep up with; owning
the protocol is not a list at all. It is also every slepau at once rather than
just kurji — `/auth/user/<id>/photo` and anything vreji or zarci embeds ride
the same door.

What it does with a request:

- **Method, query and headers travel.** `Range` and the conditional headers go
  out as they came in, so seeking a video and revalidating a thumbnail behave
  the way they do in a browser, and the status comes back untouched — kurji's
  `202 Accepted` + `Retry-After` for a build it predicts will be slow still
  reaches `Media.svelte`'s `on_error`/`retry_after` loop.
- **`accept-encoding` is dropped.** This client is built without the gzip and
  brotli features, so asking for an encoding we can't undo would hand the
  webview bytes it can't read. Hop-by-hop headers are stripped on the way
  back for the same reason.
- **The cookie is ours.** `Set-Cookie: auth=…` is absorbed by the core
  (`http::take_headers`, shared with `http_fetch`) rather than handed to the
  webview, so there is still exactly one token and it lives on the Rust side.
- **Unreachable is `503` with the reason in it**, never an invented answer. An
  element only ever says "error"; the sentence is for `retry_after` and the
  log.
- **`GET /auth/user` is the one HTTP answer the shell caches.** Every island
  decides "am I a member?" by that fetch, and the members' whole UI — cached
  notes included — sits behind the gate it feeds; a node that is down must
  read as *offline* there, never as "you're nobody". So `http::forward`
  remembers the claims a live answer named a somebody with, and replays them
  (marked `x-talebox-cached: 1`) when the node is unreachable or answers 5xx
  — but only while the shell still holds a token. The cache never overrules
  a sign-out: no token means no replay, an answer of `public` (a downgraded
  cookie) clears it, and so does any token change — mint, clear, or the
  shell's own logout — so one member's identity can't answer for another's
  token.

The bridge's `fetch` patch stays, and not out of caution: `http_fetch` is what
captures a login's `Set-Cookie` and what queues a photo the node didn't take.
The door would carry those requests correctly, but it would carry them past
the journal. The two share `is_node_path` — one rule, written twice, pinned on
both sides (`protocol.rs`'s `the_door_routes_what_nginx_routes` and
`bridge.test.js`'s `the patched global routes the table the front door
routes`). A path only one of them claims is a request that behaves differently
depending on which element made it.

### Element media does not come through here

A door that answers in one piece is a video that cannot be scrubbed: the
handler's answer is buffered whole, and what reaches the webview when the
scheme is `tauri` on Android is a body with no `content-length` on it — so
`duration` stays `NaN`, `seekable` is empty and the player plays a window and
stops (`MEDIA_WINDOW` here is the door's own cap on that). `<img>`, `<audio>`,
`<video>` and `<object>` therefore load from a **loopback HTTP origin**
(`media_origin.rs`): a real server on `127.0.0.1`, one ephemeral port, which
forwards the same node paths with the same cookie and streams the answer back
with its status, its length and its ranges intact.

The paths carry a per-launch secret (`http://127.0.0.1:<port>/m/<32 hex>/…`)
because a loopback port is reachable by every app on the phone; a request
without it is a plain 404. The page learns the url — prefix and all — as
`__talebox__.media_origin`, appended to the bridge; an empty string means the
port couldn't be taken and the web falls back to the door. `[media] serving
…` in logcat is which origin this launch serves.

The door keeps everything else, and it is still the road for a `fetch`, a
download, and any path the web has not moved. Deciding to keep both is what
lets media stop being buffered without the rest of the door growing a second
lifetime: a media answer may only be trickled, and everything else is small
enough to hold.

## The bridge

`app/src/bridge.js` defines `window.__talebox__` exactly as
`web/common/stores/bridge.ts` expects (`version`, `make_socket`, `fetch`,
`pending`, `on_pending`). It's injected as a Tauri **init script**, not a
`<script>` tag: the bundles we host are the ones nginx serves, byte for byte.

Two decisions worth knowing:

- **The socket carries text, not binary.** `SocketDB._on_message` brotli-
  decompresses anything that isn't a string. The core already decodes chunk's
  brotli replies (it has to — it reads them), so it hands the decoded JSON
  text over IPC and the bridge delivers `{data: <string>}`. `on_message(text)`
  and chunk's `store.js` override behave exactly as in a browser, and the
  brotli path stays load-bearing there, where the node really does send bytes.
- **The core carries chunk's stream, kurji's and tavla's; the rest are
  refused, not re-pointed.** A page holds more than one `SocketDB`: chunk's
  editor pulls in `MediaPicker.svelte`, which brings kurji's store and its
  `/kurji/stream`, and the chat island holds `/tavla/stream` for the views
  every device of a member shares (`slepau/tavla/readme.md`). All are
  carried, and **every message names its stream** in both directions
  — `socket_send(text, stream)` on the way out, `{stream, text}` on
  `talebox://socket` on the way back. That is not decoration: every core
  message reaches every bridge socket, and two `SocketDB`s each numbering
  their ids from 1 would otherwise answer each other's requests. kurji's and
  tavla's are *secondary* connections (`Config::primary` is false,
  `SECONDARY_STREAMS`): they carry reads, skip the whoami probe and the seal
  poll, and each feeds its **own** cache (`media_cache.json`,
  `tavla_cache.json`) — `user` and `views/…` exist on every service, and one
  map would hand the editor somebody's photo stats as a note. A namespace
  each is what lets kurji's lists and tavla's transcripts answer last-known
  offline the way chunk's notes do (docs/offline.md). tavla's writes are
  doors (PATCH/DELETE) and its tokens are SSE, both through the bridge's
  `fetch` and the front door, so nothing on its stream is ever a write.
  A stream the core still doesn't carry (vreji, samn, zarci) gets a socket
  that reports **open** (so `SocketDB` neither backs off nor sets
  `socket_status$` — one store shared by every `SocketDB` on the page, which
  would otherwise tell the member the *notes* lost their connection) but
  answers every request expecting a reply with `Err: The app doesn't carry
  vreji yet`. Every app's store must pass `make_socket` — the ones that don't
  dial Tauri's own origin and die.
- **The bridge socket is open from birth and never closes itself.** It is a
  socket to the *core*, not to the network: the core accepts writes offline
  (they go to the journal) and answers reads from its cache. Reporting
  "closed" would make `SocketDB` back off for a minute and leave the app
  blank, which would be both a lie and a worse app. What the network is doing
  is `pending().state`, which the honesty widget renders — it can say
  "offline" without anybody spinning.
- The bridge also patches the **global `fetch`** for node paths only
  (`/auth/…`, `/chunk/…`, `/kurji/…`, minus the pages the shell serves).
  `web/common/stores/user.ts` calls the bare global, and inside the shell that
  would otherwise hit Tauri's asset protocol and get `index.html` back with a
  cheerful 200. Asset requests keep the real `fetch`; `Request` objects do
  too.

### Commands and events

| Command | Answers with |
|---|---|
| `family_get` / `family_set(spec)` | the active family (root, spoken name, first box, token) / boot a key or invite |
| `families` / `family_switch(root)` | what this install holds, with the running one marked / boot another held family |
| `logout` | clears the token; the journal stays for a re-login drain |
| `socket_send(text, stream?)` | nothing; replies arrive as `talebox://socket`. A write's reply is the journal's own answer — `Ok` once the entry is in it, else the reason it wouldn't take it. `stream` defaults to `/chunk/stream` |
| `write(resource, value, base?)` | the journal's own answer, the same way: `Ok` once the entry is in it, else why it wasn't saved |
| `request(resource, value?)` | the node, or the cache when it can't be reached |
| `pending` / `cached(resource)` | the queue / the value the UI should show |
| `http_fetch(request)` | the transport shim (status, headers, text body) — captures `Set-Cookie: auth=` from login responses, clears on logout |
| `shell_state` | family + pending + version + this device's short id + whether a scanner exists, for the shell's own screen |
| `scan` | the platform's code scanner, one string back — the same thing the field takes (`null` when the member backs out). Android's is our own camera + ML Kit's bundled detector (`Scanner.kt`, `QrScanActivity.kt`); everywhere else it refuses in a sentence, and `shell_state.scan` is false so the shell draws no button |
| `log(level, message)` | nothing; prints the webview's console (see below) |

Login is **not** a dedicated command: the Svelte `/login` app's
`fetchJson('/auth/login')` goes through the bridge's `fetch` → `http_fetch`,
which captures the `Set-Cookie: auth=<token>` response and stores it in the
keystore. This is why the shell doesn't duplicate the login UI — sign-in,
Reset and the invite landing all come from the Svelte app unchanged.

| Event | Payload |
|---|---|
| `talebox://socket` | `{stream, text}` — the stream it belongs to, and a JSON `SocketMessage` **as text** |
| `talebox://status` | `{state, reason?}` |
| `talebox://pending` | `{count, resources, state, synced_at?}` |
| `talebox://acked` | `{op, outcome, id, conflict_id}` |
| `talebox://refused` | `{op, resource, reason}` — the write stays queued |
| `talebox://reminted` | `{from, to}` — a taken id, re-minted |
| `talebox://open` | `{seq, path}` — a clicked notice; the bridge turns it into an `<a href>` click so the shell swaps the island. The core keeps the same path beside its `seq` for the webview's own cold-start read (`open_current`), so a tap that launched the app — before any page was listening — still lands |

### Seeing the webview's logs

WebKitGTK keeps console output to itself, and a phone has no terminal to open
devtools in — so the bridge **copies `console.*` into the core's log**, along
with uncaught errors and unhandled rejections. One terminal holds the whole
story:

```
[… INFO  talebox_app_lib::core] Core started against http://…/chunk/stream
[… INFO  webview] [talebox] bridge up on /chunk/app
[… INFO  webview] [talebox] the app asked for a socket (ws://…/chunk/stream)
[… INFO  webview] [talebox] bridge socket open (ws://…/chunk/stream)
```

The real console is still called first, so devtools (right-click → *Inspect
Element* in a `cargo tauri dev` build) loses nothing. The target is `webview`,
so env_logger's filters work as usual:

```sh
LOG_LEVEL=info,webview=debug app run     # the webview's console.debug too
LOG_LEVEL=info,webview=warn  app run     # only when it goes wrong
```

Those three bridge lines are the ones to read first when the app says
"Connection lost, reconnecting…":

| What the log says | What it means |
|---|---|
| no `bridge up` line | the init script never ran; nothing else will work either |
| `a real WebSocket was opened` | some store didn't pass the bridge's `make_socket`, so it dialled Tauri's own origin — which serves assets, not streams. `cargo tauri dev`'s own `/__tauri_cli` socket is excluded. |
| no `asked for a socket` at all | the app never tried; look at what threw before it |
| `the app closed the bridge socket` | the bridge worked and something in the app hung up |

The real-`WebSocket` warning is a standing invariant, not a debugging aid: in
the shell **all network belongs to the core**, so a socket that isn't the
bridge's is a bug by construction, and it fails looking exactly like a dead
node.

### Where a write's `base` comes from

The SPAs send `{resource, value}` and know nothing about journals. The shell
supplies the rest: `base = fnv1a(cache[resource])`, i.e. the version the
writer believed it was editing, and `None` (a create) when nothing is cached.
The cache is written at *queue* time, so reopening the app offline shows what
the member typed. When a `…/value/diff` broadcast arrives — meaningful only to
whoever holds the old value, which is the webview — the shell re-reads the
full value rather than re-implementing chunk's diff, so the next write's
`base` stays honest.

### A photo picked in airplane mode

The journal's second consumer, and the first that isn't a note. It was chosen
because it is stage-proof by construction: immutable content can't conflict,
and kurji's `by_hash` dedup already makes a re-POST a no-op.

An upload is a `POST /kurji/media`, so it goes through the bridge's `fetch`
like every other request. The change is what happens when that POST *doesn't
come back*:

1. `http::forward` tries the family's boxes, current first — online behaviour is
   unchanged, down to the `Media` json the webview gets back.
2. If the transport fails (nobody answered, or the answer was lost), the bytes
   are **spooled** into `families/<hex root>/spool/<minted proquint>` and a
   journal entry is pushed under `media/uploads/<that name>`, carrying a
   reference — `{file, mime, size}` — and never the photo. The journal is a
   record log, fsync'd per append; a five-megabyte JPEG has no business inside
   it.
3. The webview gets a real `202 Accepted` with `{queued: true, resource}`. Not
   an invented `Media`: the app does not get to say a photo is at home when it
   isn't. What it *does* say is the honesty widget's, unchanged — the entry is
   in `pending.count` and in `pending.resources`, so it wears the same grey
   check a note typed on the train does.
4. On reconnect the core drains it over HTTP rather than over the socket, one
   photo at a time and on a task of its own, so a slow upload never holds the
   stream a note is waiting on. `client::conn::Uploader` is the seam; the app's
   implementation (`http::ShellUploader`) is `forward` with the body coming off
   the spool.
5. The spooled file is deleted by a **sweep**, not by the ack: the spool is
   trimmed to exactly the files the journal still refers to, queue *and*
   awaiting-durable tail. An entry that only moved along the tail hasn't
   finished leaving, so its bytes stay; an orphan from a kill between the
   spool write and the journal append goes at the next open.

Retrying is the point, not the risk. Before each POST the core writes a
`<file>.try` marker, so a retry after a lost answer *knows* it is one and the
app is told `duplicate` rather than `created` — kurji answers a `by_hash` hit
exactly as it answers a store, so it can't tell us. The journal's op id rides
along as `x-talebox-op`, which makes the two attempts one request wherever
anybody is reading logs. Acceptance item 8 (`web/e2e/kurji_offline.test.js`)
drives the whole thing against a live kurji: airplane mode, kill -9, reconnect,
retry, one photo.

## Data on disk

`tauri::Manager::path().app_data_dir()` (override with `TALEBOX_DATA`), which
on Linux is `~/.local/share/dev.talebox.app`:

```
device.key                        one per install (unchanged)
families.json                     what this install holds: root, name, when last used
families/<hex root>/family.json   the cached record (doc, root, sig, epoch, digest)
families/<hex root>/token         owner-only file (client::secret::FileToken)
families/<hex root>/journal       the queue (append-only, fsync per append)
families/<hex root>/cache.json
families/<hex root>/spool/        queued photos' bytes, one file per upload
families/<hex root>/kurji.journal   kurji's connection needs one; it stays empty
families/<hex root>/kurji_cache.json  kurji's last-known answers, its own namespace
families/<hex root>/tavla.journal / tavla_cache.json  the same for tavla's wire
families/<hex root>/deletes.json  notes deleted offline, waiting for a box
families/<hex root>/outbox.json  replies typed into a bubble, waiting for a box
families/<hex root>/notices.json  what this device has already said (told-set)
families/<hex root>/media_blobs/  viewed media bytes, a capped LRU (256 MiB)
```

The layout is owned by `client::family::store`, which the core, the app and
dacru all read. The `media*` names are **on disk and stay spelled that way** —
the service renamed to `kurji`, its data at rest did not. Renaming them would
make every installed app throw away the cache and blobs it already has for
nothing.

One directory per family, named by the root public key in hex — a spoken name
is display-only and a 32-bit fingerprint can collide, so it never names a
directory. Pointing the app at another family never mixes two queues, two
caches or two tokens — and never hands one family's cookie to another.

## The desktop stays up

Closing the window hides it; the process keeps running behind a tray with
two items, *Open Talebox* and *Quit*, and a left click on the icon shows or
hides the window. That is not a preference — a process that isn't running
renews no session (D7's cliff), drains no journal and walks no mirror, and
all three are what make the app trustworthy when you open it again. The
tray is the condition, not the decoration: if it can't be built (no status
area, a session that doesn't do trays), nothing is prevented and a close
quits, exactly as before. Android and iOS grow neither — a phone has a
launcher and a task switcher, and would rather we didn't hold anything
open. `TALEBOX_ROOT` (a family's root key in hex), `TALEBOX_RECORD` (a
signed record file) and `TALEBOX_DIRECTORY` are read as defaults for the
first-run boot, `TALEBOX_STREAM`/`TALEBOX_BROTLI` for the wires — exactly
like `client`'s headless binary. A per-family build bakes its key with
`TALEBOX_EMBED_ROOT=<hex> cargo build` (a build-time spelling of its own,
so a lane's runtime `TALEBOX_ROOT` is never accidentally embedded).
`TALEBOX_NODE` is gone: a client holds a key, never an address.

**Linux's tray is ours, not Tauri's** (`src/tray/sni.rs`). Tauri's is
libayatana-appindicator there, and it fails all three jobs at once: it
publishes `IconName` as an absolute file path where the spec wants an icon
*theme* name, exports no `ContextMenu`, and never forwards `Activate`. On a
host that reads the spec literally — swaybar — that is a red `:(` that
ignores both mouse buttons, while `TrayIconBuilder::build()` returns `Ok`
and we happily start preventing closes. So the item and its
com.canonical.dbusmenu are spoken directly (ksni, over the zbus notify-rust
already pulls in): the icon travels as pixels, a left click arrives as
`Activate`, and the menu is real for the hosts that draw menus. macOS and
Windows keep Tauri's tray, which is the right answer there.

**And the tray is no longer the only way in or out.** Some status areas can
render an icon and still not draw its menu — swaybar's tray is `// TODO
menu` to this day — so a second `talebox-app` raises the one already
running and `talebox-app --quit` stops it (single-instance, registered
first in `lib.rs`). The launcher entry is the first of those and its Quit
action is the second (`pkg/talebox.desktop`), which puts both a right-click
away from wherever a person starts apps. It also keeps a second core off
the same journal, which nothing used to.

The token is a file behind whatever full-disk encryption the device has —
`client::secret`'s honest floor. Platform keystores implement the same
`TokenStore` trait when someone wires them up.

## Running against a dev stack

```nu
source scripts/source.nu
app stack            # nginx + auth + chunk + kurji under .tmp/app_stack, then the app
app stack --bundled  # …running the app we *ship*, not the dev loop (read on)
```

The stack is also usable on its own, which is how you compare the two doors
against one set of data:

```nu
stack up             # -> {node: http://chunk.localhost:8123, root, record, ws, …}
app run --family $stack.root --record $stack.record --bundled
xdg-open http://chunk.localhost:8123/chunk/app        # the guest door, same db
stack down
```

`stack up` (`scripts/stack.nu`, shared with the e2e suite) returns a record —
`{node, root, record, ws, dir, ports, profile, names}` — and takes `--dir`,
`--label` and `--seed "user:pass"` so two callers can each have their own
corner and their own first user. `root`/`record` are the stack's own family:
`talebox doc init` mints a root key and signs an epoch-1 record naming the
stack's door, because the app boots key-first and needs a real record.

It does **not** write its own nginx config, and it doesn't template anybody
else's either: it calls `nginx render stack`, the same renderer every other
lane uses, which turns `config/routes.toml` into a complete disposable prefix
dir under `.tmp/app_stack/`. Same front-door layout, ports from the table's
`stack` lane (+120: auth 4121, chunk 4122, kurji 4123, vreji 4124), nginx
unprivileged on 8123 — so a dev stack on 4001-4003 can keep running. No
tracked file is touched.

That is not tidiness, it's the lesson from a real bug. An earlier version of
`stack up` hand-rolled a "minimal" config and omitted `include mime.types`, so
nginx served every `.js` as its built-in `default_type` (`text/plain`) and the
browser refused every module script — Firefox reports that as
`NS_ERROR_CORRUPTED_CONTENT`, which reads like a compression bug. The app never
noticed, because its assets come from Tauri's asset protocol; only the guest
door broke. A second config is a second thing to keep in sync, and the drift is
invisible from the door you happen to be testing. Rendering from the table is
what makes that class of drift impossible: there is no second config to keep in
sync. (If you hit something like it: hard-reload afterwards, since the browser
cached the bad responses under the same hashed URLs.)

or against the ordinary dev loop, which is one command now:

```nu
dev up         # terminal 1 — web watch + nginx :8000 + auth/chunk/kurji
app run        # terminal 2 — the family the app last used (or the key screen)
```

`dev up` renders the dev nginx, spawns the services with pids and logs under
`.tmp/run/`, and prints the door. No sudo (nginx on :8000, not :80) and no
`/etc/hosts` — `*.localhost` is loopback by RFC 6761. `dev down` takes it
back down.

### `cargo tauri dev` is not the app we ship

With no `devUrl` in `tauri.conf.json`, the Tauri CLI starts **its own dev
server** and points the webview at it — `http://127.0.0.1:1430`, an origin the
front door never sees. Every difference below followed from that, and the last
one is fatal now that the door exists: a custom protocol handler is not
reached from an http origin, so `<img src="/kurji/…">` cannot resolve there at
all.

So `app run` passes **`--no-dev-server`**: the webview loads
`tauri://localhost` off the embedded bundle, the same door a release uses. The
frontend here is static and `app_dist` has already built it, so the dev server
only ever bought a reload without a rebuild — and `--additional-watch-folders
../dist` buys that back, since `build.rs` embeds `app/dist` at compile time.
`app run --dev-server` puts the old lane back if you want it.

| | `app run --dev-server` | `app run` and `--bundled`, and every release |
|---|---|---|
| origin | `http://127.0.0.1:1430` | `tauri://localhost` (Linux/macOS; `http://tauri.localhost` on Windows/Android) |
| assets | HTTP, live-reloaded | embedded, through `protocol.rs` |
| node paths | the dev server's 404 | proxied to the node, cookie and all |
| secure context | yes — service workers register | custom scheme — they don't |
| `localStorage` | one origin's | a *different* one |
| `history.pushState` | plain http, always allowed | a custom scheme; webview-dependent |

A routing, storage or asset bug could exist in exactly one of them. The
`PREFIX` bug below was invisible in dev and blanked the whole notes page in the
bundle. That is what closing the gap is for — but `--bundled` is still a
release build of the bundle that shipped, so **anything touching routing,
storage or asset resolution is still worth seeing there before it counts as
fixed.**

The bridge logs what each webview reports, at `debug`, for exactly this reason:

```
LOG_LEVEL=info,webview=debug app stack --bundled
[… DEBUG webview] [talebox] env: origin=tauri://localhost path=/chunk/app PREFIX=/chunk URL_IS_LOCAL=true
[… DEBUG webview] [talebox] history.replaceState -> /chunk/app/well/
```

That first line is the one to read when a page renders its chrome and no
content; `pushState`/`replaceState` are logged (and a refusal is an error)
because a webview that silently refuses them leaves an SPA with no route and
no complaint.

`app run --family <hex> --record <doc.json>` hands the app a family for this
run and `stack up` prints both; without them first run shows the key screen.

## Tested vs best-effort

This is the plan's own position, not a promise:

| Target | Status |
|---|---|
| **Linux desktop** | first-class. Where the dev loop runs, and smoke-tested against a live auth+chunk+nginx stack: window + bridge injection, `/auth/user` through the `fetch` shim, chunk mounting and subscribing over the bridge socket, and a full round trip — a note created from outside the app produced a `chunks` broadcast that reached the webview and made it re-request its views. Cache and journal files land where they should and survive a restart. |
| **Android** | second, and the point of the exercise. The layout is mobile-ready (`mobile_entry_point` in the lib, cdylib/staticlib, ring TLS, no OpenSSL) and `app android` encodes the toolchain — but **nothing here has been built or run on a device or an emulator**. Expect the usual first-run friction: SDK/NDK versions, `cargo tauri android init`, the Android System WebView on whatever the family phone runs. |
| **macOS / Windows** | best-effort, untested webview matrix. Nothing in the code is platform-specific; `bundle.targets` would need the platform's own entries. |

The named ongoing tax is the **webview matrix**: test on the oldest webview a
family device actually runs (WebKitGTK here, Android System WebView there).
The bundles are ES-module builds with Parcel's `nomodule` fallbacks, unchanged
from the browser.

### Known gaps, written down rather than papered over

- ~~**Blocked on `client::conn`:** the websocket handshake was missing its
  `Connection`/`Upgrade`/`Sec-WebSocket-*` headers, which `tungstenite`
  expects the caller to supply when handed a pre-built `Request`.~~ Fixed in
  `client/src/conn/mod.rs` (`generate_key()` + four headers) and covered
  end-to-end by `web/e2e/core.test.js`, which drives the same `conn` against
  a live chunk.
- ~~**Media bytes.** `<img src="/kurji/…">` is an element load, not a `fetch`,
  so it hits the asset protocol and doesn't resolve.~~ Fixed by owning the
  protocol instead of shimming the elements — see "The front door". kurji's
  stream, its uploads and now its pixels are all carried, and so is every
  other slepau's.
- ~~**Offline media reads.** kurji's connection feeds no cache — resource names
  collide with chunk's — so a photo *list* fails honestly with no network
  instead of showing the last one, and the front door answers an `<img>` with
  a `503` rather than the bytes it fetched last week.~~ Fixed by giving kurji
  its own cache namespace (`kurji_cache.json`) and viewed bytes a capped disk
  LRU (`blob_cache.rs`, keyed by path + query, 256 MiB; a `Range` is never a
  cache entry — a whole answer is kept and sliced here instead) —
  see docs/offline.md. Bytes never seen from this device still need the node.
- **The guest face.** `/page/<id>`, chunk's logged-out shared page, is on the
  front door's table in `config/routes.toml` but not on the app's: neither
  `is_node_path` claims it. Nothing in the bundles links to it from inside the
  shell, and adding it would change what the `fetch` patch carries too.
- **QR scanning** is built, the phone's way and only the phone's: the first
  screen's Scan button (Android) asks for CAMERA, opens our own CameraX
  preview (`QrScanActivity.kt`) and reads frames with ML Kit's *bundled*
  barcode detector (`com.google.mlkit:barcode-scanning`, `Scanner.kt` +
  `commands::scan`), then puts the string it reads in the same field a paste
  fills. The model is linked into the APK and inference is on-device, so no
  Play services *app* is needed; ML Kit is still Google code and the four
  `com.google.android.gms:*` libraries we ship are named in "The scanner",
  above. A denied camera, or a phone with none, is refused in a sentence
  rather than shown a dead button. Everywhere else `shell_state.scan` is false
  and the shell draws no button at all: a desktop webcam is not this road, and
  the paste / `TALEBOX_ROOT`/`TALEBOX_RECORD` doors are unchanged. The camera
  paint itself is still a device-pass.
- **Share links** work again (F6): `web/common/utils/origin.js` asks the
  bridge's `family()` and caches the family's `at` (`last_good` first), so
  in-app share links and invite snippets name the box, not the webview
  origin. Its export is `box_origin` (F7 renamed it from `node_origin`),
  and `InviteLink.svelte` reads it.
- **iOS.** No lane at all: there is no Mac in this repo, so the scripts don't
  pretend to have one. `tauri.conf.json`'s `bundle.iOS` and
  `src-tauri/Info.ios.plist` (`NSAllowsLocalNetworking`, for a node at
  `http://something.local`) are all that survive of it — neither changes how
  the app behaves anywhere else.
- **Icons.** `src-tauri/icons/` is rendered by `optics render`
  (`scripts/optics.nu`) from the svgs in `web/common/optics/`, along with the
  Android launcher rasters and the Android TV banner
  (`gen/android/app/src/main/res/drawable-xhdpi/banner.png`, the manifest's
  `android:banner`), and gitignored — run it once after a fresh clone, before
  `cargo check` here. Only the adaptive-icon XMLs and `colors.xml` stay
  tracked.
