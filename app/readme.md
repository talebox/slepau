# The Talebox app — Tauri 2 shell

The webview renders the Svelte bundles that already exist. **All network
belongs to the core** (`client/`), which lives on the Rust side of the IPC:
writes land in a journal first, always, and online is just a journal that
drains instantly.

```
app/
	Cargo.toml            its own cargo workspace (the root one `exclude`s us)
	src/                  the shell's own screen — plain HTML/JS, no build step
		index.html          first run: node address → login → done
		shell.js            …and nothing else it doesn't need
		shell.css
		bridge.js           window.__talebox__, injected as a Tauri init script
		bridge.test.js      …and its suite (node --test, run by check_app)
	src-tauri/
		Cargo.toml
		build.rs            assembles app/dist from app/src (see "app/dist")
		tauri.conf.json
		Info.ios.plist      iOS-only keys, merged into the generated Info.plist
		capabilities/       core:default, for the one window
		icons/icon.png      placeholder — see "Icons"
		src/lib.rs          run(): state, window, commands, event pump
		src/main.rs         the desktop entry
		src/core.rs         Shell state: journal, cache, token, pending, events
		src/commands.rs     what the webview may ask for
		src/http.rs         the transport behind the bridge's fetch, and the
		                    uploader that drains queued photos over it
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
# node is already here for the web build; `check_app` uses it for bridge.test.js
# Arch:
sudo pacman -S webkit2gtk-4.1 libsoup3 gtk3 librsvg patchelf pkgconf
# Debian/Ubuntu:
sudo apt install libwebkit2gtk-4.1-dev libsoup-3.0-dev libgtk-3-dev \
                 librsvg2-dev patchelf pkg-config build-essential
```

A missing webkit2gtk shows up as a `pkg-config` failure while `cargo check`
builds the `webkit2gtk`/`soup3` crates — it is a system dependency, not a
cargo one, and nothing in `app/` can paper over it.

TLS is rustls with **ring** (no OpenSSL, no cmake): the same provider
`client`'s tokio-rustls picks, installed once in `run()`.

### Android (the second target — the phone is the itch)

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi \
                  i686-linux-android x86_64-linux-android
export ANDROID_HOME=~/Android/Sdk
export NDK_HOME=$ANDROID_HOME/ndk/<version>
export JAVA_HOME=<a JDK 17+>          # the Android Gradle Plugin needs it
cd app/src-tauri && cargo tauri android init   # once; writes gen/ (gitignored)
```

Signing a release APK/AAB — `build_app_android` writes these into
`app/src-tauri/gen/android/keystore.properties` (gitignored) when they're set,
and says so out loud when they aren't:

| Variable | What |
|---|---|
| `TALEBOX_KEYSTORE` | path to the `.jks`/`.keystore` |
| `TALEBOX_KEYSTORE_PASS` | its password |
| `TALEBOX_KEY_ALIAS` | the key alias inside it |
| `TALEBOX_KEY_PASS` | the key's password (defaults to the keystore's) |

Without a keystore you get an unsigned build, which is fine for a phone you
own: `build_app_android --debug` produces a sideloadable APK.

### iOS (the store lane — macOS only)

An external dependency with **zero architectural feedback**: nothing inside
the app changes for it, which is the whole point of doing it last. One Apple
account publishes for every family; what ships is the same shell, pinning
*your* node and phoning home to nobody.

Everything below needs a Mac. This repo develops on Linux, so `scripts/app.nu`
refuses with a sentence rather than a missing-Xcode backtrace — `ios_ready`
checks the OS, `xcrun`, `cargo tauri`, the rust targets and the icon source,
and names whichever one is missing.

In order, for a human with an Apple Developer account:

1. Install Xcode from the App Store, then `xcode-select --install`.
2. `rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios`
   and `cargo install tauri-cli --version '^2'`.
3. In the Developer portal: register the bundle id `dev.talebox.app`, create
   a distribution certificate and a provisioning profile for it, and note the
   ten-character **Team ID**.
4. Put the certificate in the login keychain yourself —
   `security import <cert>.p12 -k ~/Library/Keychains/login.keychain-db -T /usr/bin/codesign`.
   The script checks (`security find-identity -v -p codesigning`) and says so
   when it isn't there; it will not import somebody's `.p12` behind their back.
5. Hand it the rest, from the environment or from `keys/ios/` (gitignored,
   like every other key here):

   | Variable | `keys/ios/` | What |
   |---|---|---|
   | `TALEBOX_APPLE_TEAM` | `team` | the Team ID. Exported as `APPLE_DEVELOPMENT_TEAM`, which is what `cargo tauri ios init/build` reads — it is never written into `tauri.conf.json`, because the account is the publisher's, not the repo's |
   | `TALEBOX_IOS_PROFILE` | `*.mobileprovision` | copied into `~/Library/MobileDevice/Provisioning Profiles/` for Xcode to find |

6. `init_app_ios` once (icon set + `cargo tauri ios init` → `gen/apple`,
   gitignored like `gen/android`), then `build_app_ios` for the store or
   `build_app_ios --debug` for a device you own. `run_app_ios` is the
   simulator loop — and it is `cargo tauri dev` all over again, so anything
   about routing, storage or asset resolution has to be seen under
   `build_app_ios --debug` before it counts.
7. Upload with Xcode's Organizer or `xcrun altool --upload-app -f <the .ipa>`.

Two pieces of iOS-only configuration live in the repo, and neither changes
how the app behaves anywhere else:

- `tauri.conf.json`'s `bundle.iOS.minimumSystemVersion`.
- `src-tauri/Info.ios.plist`, merged into the generated Info.plist:
  `NSAllowsLocalNetworking` plus the usage description iOS 14+ requires
  before an app may touch the LAN at all. A family's node is often at
  `http://something.local`, and without this the app would simply never
  reach it. It is the narrow exception — not `NSAllowsArbitraryLoads` — so
  anything off the local network still has to be https.

None of this has been run: there is no Mac here. It is written from the
documentation and from what the Android lane already does, and the first
person with an account should expect to correct a detail or two.

## Commands

```nu
source scripts/source.nu

app_web              # yarn build in web/ (the same --public-url /web bundles)
app_dist             # assemble app/dist (shell + bundles, at the right URLs)
run_app              # app_web + app_dist + cargo tauri dev
run_app --node http://localhost:8000 --data .tmp/app
run_app --bundled    # build a real binary and run *that* (asset protocol)
stack_up / stack_down  # the throwaway node: auth + chunk + media + nginx :8123
build_app            # release bundle (deb + AppImage) under src-tauri/target
build_app_android    # APK; --debug for an unsigned sideload
init_app_ios         # macOS only: icon set + `cargo tauri ios init`
run_app_ios          # macOS only: the simulator/device dev loop
build_app_ios        # macOS only: the .ipa; --debug for a device you own
check_app            # bridge.test.js + cargo check + fmt --check + test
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
  `web/common/utils/prefix.test.js` for why it can't be a hostname guess). The
  bundles are therefore mirrored into the same URL layout nginx serves — the
  front-door layout `scripts/nginx.nu` renders from `config/routes.toml`:

	| URL | File |
	|---|---|
	| `/` (and anything unknown) | the shell's own screen |
	| `/chunk/app` | `web/dist/chunk/index.html` |
	| `/chunk/` | `web/dist/chunk/home.html` |
	| `/login` | `web/dist/login/index.html` |
	| `/web/…` | `web/dist/…` (every hashed asset, untouched) |

	Tauri's asset resolution falls back `path` → `path.html` →
	`path/index.html` → `index.html`, which is why `/chunk/app` resolves and
	why any path we don't serve lands on the shell's screen instead of a
	blank 404. The honesty widget's "Signed out — tap to sync" goes to
	`/login`, and the shell's screen shows the sign-in form when it's opened
	there — never a redirect back to the notes, or a stale token would bounce
	the app between the two forever.

- **`app_dist` has to run before cargo.** `build.rs` declares `../dist` as a
  `rerun-if-changed` input, so a reassembled bundle does rebuild the crate —
  but a bundle assembled *after* the build is still the old one inside the
  binary.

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
- **The core carries chunk's stream and media's; the rest are refused, not
  re-pointed.** A page holds more than one `SocketDB`: chunk's editor pulls in
  `AllSelectable.svelte`, which brings media's store and its `/media/stream`.
  Both are carried, and **every message names its stream** in both directions
  — `socket_send(text, stream)` on the way out, `{stream, text}` on
  `talebox://socket` on the way back. That is not decoration: every core
  message reaches every bridge socket, and two `SocketDB`s each numbering
  their ids from 1 would otherwise answer each other's requests. media's is a
  *secondary* connection (`Config::primary` is false): it carries reads, skips
  the whoami probe and the seal poll, and feeds no cache — `user` and
  `views/…` exist on both services, and one cache for two connections would
  hand the editor somebody's photo stats as a note.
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
  (`/auth/…`, `/chunk/…`, `/media/…`, minus the pages the shell serves).
  `web/common/stores/user.ts` calls the bare global, and inside the shell that
  would otherwise hit Tauri's asset protocol and get `index.html` back with a
  cheerful 200. Asset requests keep the real `fetch`; `Request` objects do
  too.

### Commands and events

| Command | Answers with |
|---|---|
| `node_get` / `node_set(node)` | the configured node + whether we hold a token |
| `logout` | clears the token; the journal stays for a re-login drain |
| `socket_send(text, stream?)` | nothing; replies arrive as `talebox://socket`. `stream` defaults to `/chunk/stream` |
| `write(resource, value, base?)` | queues a journal entry |
| `request(resource, value?)` | the node, or the cache when it can't be reached |
| `pending` / `cached(resource)` | the queue / the value the UI should show |
| `http_fetch(request)` | the transport shim (status, headers, text body) — captures `Set-Cookie: auth=` from login responses, clears on logout |
| `shell_state` | node + pending + version, for the shell's own screen |
| `log(level, message)` | nothing; prints the webview's console (see below) |

Login is **not** a dedicated command: the Svelte `/login` app's
`fetchJson('/auth/login')` goes through the bridge's `fetch` → `http_fetch`,
which captures the `Set-Cookie: auth=<token>` response and stores it in the
keystore. This is why the shell doesn't duplicate the login UI — Register,
Reset, and the "as admin?" checkbox all come from the Svelte app unchanged.

| Event | Payload |
|---|---|
| `talebox://socket` | `{stream, text}` — the stream it belongs to, and a JSON `SocketMessage` **as text** |
| `talebox://status` | `{state, reason?}` |
| `talebox://pending` | `{count, resources, state, synced_at?}` |
| `talebox://acked` | `{op, outcome, id, conflict_id}` |
| `talebox://refused` | `{op, resource, reason}` — the write stays queued |
| `talebox://reminted` | `{from, to}` — a taken id, re-minted |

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
LOG_LEVEL=info,webview=debug run_app     # the webview's console.debug too
LOG_LEVEL=info,webview=warn  run_app     # only when it goes wrong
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
and media's `by_hash` dedup already makes a re-POST a no-op.

An upload is a `POST /media/media`, so it goes through the bridge's `fetch`
like every other request. The change is what happens when that POST *doesn't
come back*:

1. `http::forward` tries the node first — online behaviour is unchanged, down
   to the `Media` json the webview gets back.
2. If the transport fails (nobody answered, or the answer was lost), the bytes
   are **spooled** into `nodes/<node>/spool/<minted proquint>` and a journal
   entry is pushed under `media/uploads/<that name>`, carrying a reference —
   `{file, mime, size}` — and never the photo. The journal is a record log,
   fsync'd per append; a five-megabyte JPEG has no business inside it.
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
app is told `duplicate` rather than `created` — media answers a `by_hash` hit
exactly as it answers a store, so it can't tell us. The journal's op id rides
along as `x-talebox-op`, which makes the two attempts one request wherever
anybody is reading logs. Acceptance item 8 (`web/e2e/media_offline.test.js`)
drives the whole thing against a live media: airplane mode, kill -9, reconnect,
retry, one photo.

## Data on disk

`tauri::Manager::path().app_data_dir()` (override with `TALEBOX_DATA`), which
on Linux is `~/.local/share/dev.talebox.app`:

```
node                            the configured home node, plain text
nodes/<node-slug>/journal       the queue (append-only, fsync per append)
nodes/<node-slug>/cache.json
nodes/<node-slug>/token         owner-only file (client::secret::FileToken)
nodes/<node-slug>/spool/        queued photos' bytes, one file per upload
nodes/<node-slug>/media.journal media's connection needs one; it stays empty
```

One directory per node, so pointing the app somewhere else never mixes two
queues, two caches or two tokens — and never hands one node's cookie to
another. `TALEBOX_NODE`, `TALEBOX_STREAM` and `TALEBOX_BROTLI` are read as
defaults for a dev loop, exactly like `client`'s headless binary.

The token is a file behind whatever full-disk encryption the device has —
`client::secret`'s honest floor. Platform keystores implement the same
`TokenStore` trait when someone wires them up.

## Running against a dev stack

```nu
source scripts/source.nu
run_stack            # nginx + auth + chunk + media under .tmp/app_stack, then the app
run_stack --bundled  # …running the app we *ship*, not the dev loop (read on)
```

The stack is also usable on its own, which is how you compare the two doors
against one set of data:

```nu
stack_up             # -> {node: http://chunk.localhost:8123, ws, dir, ports, …}
run_app --node http://chunk.localhost:8123 --bundled
xdg-open http://chunk.localhost:8123/chunk/app        # the guest door, same db
stack_down
```

`stack_up` (`scripts/stack.nu`, shared with the e2e suite) returns a record —
`{node, ws, dir, ports, profile, names}` — and takes `--dir`, `--label` and
`--seed "user:pass"` so two callers can each have their own corner and their
own first user.

It does **not** write its own nginx config, and it doesn't template anybody
else's either: it calls `render_nginx stack`, the same renderer every other
lane uses, which turns `config/routes.toml` into a complete disposable prefix
dir under `.tmp/app_stack/`. Same front-door layout, ports from the table's
`stack` lane (+120: auth 4121, chunk 4122, media 4123, vreji 4124), nginx
unprivileged on 8123 — so a dev stack on 4001-4003 can keep running. No
tracked file is touched.

That is not tidiness, it's the lesson from a real bug. An earlier version of
`stack_up` hand-rolled a "minimal" config and omitted `include mime.types`, so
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
run_dev        # terminal 1 — web watch + nginx :8000 + auth/chunk/media
run_app        # terminal 2 — node defaults to http://localhost:8000
```

`run_dev` renders the dev nginx, spawns the services with pids and logs under
`.tmp/run/`, and prints the door. No sudo (nginx on :8000, not :80) and no
`/etc/hosts` — `*.localhost` is loopback by RFC 6761. `stop_dev` takes it
back down.

### `cargo tauri dev` is not the app we ship

With no `devUrl` in `tauri.conf.json`, the Tauri CLI starts **its own dev
server** and points the webview at it. That is a different environment from a
bundled build in ways that hide and create bugs:

| | `run_app` (dev) | `run_app --bundled`, and every release |
|---|---|---|
| origin | `http://127.0.0.1:1430` | `tauri://localhost` (Linux/macOS; `http://tauri.localhost` on Windows/Android) |
| assets | HTTP, live-reloaded | embedded, Tauri's asset protocol |
| secure context | yes — service workers register | custom scheme — they don't |
| `localStorage` | one origin's | a *different* one |
| `history.pushState` | plain http, always allowed | a custom scheme; webview-dependent |

So a routing, storage or asset bug can exist in exactly one of them. The
`PREFIX` bug below was invisible in dev and blanked the whole notes page in the
bundle. **Anything touching those three has to be seen under `--bundled`
before it counts as fixed.**

The bridge logs what each webview reports, at `debug`, for exactly this reason:

```
LOG_LEVEL=info,webview=debug run_stack --bundled
[… DEBUG webview] [talebox] env: origin=tauri://localhost path=/chunk/app PREFIX=/chunk URL_IS_LOCAL=true
[… DEBUG webview] [talebox] history.replaceState -> /chunk/app/well/
```

That first line is the one to read when a page renders its chrome and no
content; `pushState`/`replaceState` are logged (and a refusal is an error)
because a webview that silently refuses them leaves an SPA with no route and
no complaint.

`run_app` passes `TALEBOX_NODE`/`TALEBOX_DATA`, so first run skips straight to
the sign-in form. Point it anywhere with `run_app --node https://talebox.example`.

## Tested vs best-effort

This is the plan's own position, not a promise:

| Target | Status |
|---|---|
| **Linux desktop** | first-class. Where the dev loop runs, and smoke-tested against a live auth+chunk+nginx stack: window + bridge injection, `/auth/user` through the `fetch` shim, chunk mounting and subscribing over the bridge socket, and a full round trip — a note created from outside the app produced a `chunks` broadcast that reached the webview and made it re-request its views. Cache and journal files land where they should and survive a restart. |
| **Android** | second, and the point of the exercise. The layout is mobile-ready (`mobile_entry_point` in the lib, cdylib/staticlib, ring TLS, no OpenSSL) and `build_app_android` encodes the toolchain — but **nothing here has been built or run on a device or an emulator**. Expect the usual first-run friction: SDK/NDK versions, `cargo tauri android init`, the Android System WebView on whatever the family phone runs. |
| **macOS / Windows** | best-effort, untested webview matrix. Nothing in the code is platform-specific; `bundle.targets` would need the platform's own entries. |

The named ongoing tax is the **webview matrix**: test on the oldest webview a
family device actually runs (WebKitGTK here, Android System WebView there).
The bundles are ES-module builds with Parcel's `nomodule` fallbacks, unchanged
from the browser.

### Known gaps, written down rather than papered over

- ~~**Blocked on `client::conn`:** the websocket handshake was missing its
  `Connection`/`Upgrade`/`Sec-WebSocket-*` headers, which `tungstenite`
  expects the caller to supply when handed a pre-built `Request`.~~ Fixed in
  `client/src/conn.rs` (`generate_key()` + four headers) and covered
  end-to-end by `web/e2e/core.test.js`, which drives the same `conn` against
  a live chunk.
- **Media bytes.** `<img src="/media/…">` is an element load, not a `fetch`,
  so it hits the asset protocol and doesn't resolve. Media's *stream* and its
  *uploads* are carried now (see "The bridge" and "A photo picked in airplane
  mode"); the pixels of an already-stored photo are still a browser story,
  and want a custom protocol handler rather than another shim.
- **Offline media reads.** media's connection feeds no cache — resource names
  collide with chunk's — so a photo *list* fails honestly with no network
  instead of showing the last one. Queued uploads are unaffected: those live
  in the journal.
- **iOS.** Written, never run: there is no Mac in this repo. See the iOS
  section above for what a human with an account has to do, and expect to
  correct a detail or two.
- **Icons.** `icons/icon.png` is a placeholder. `cargo tauri icon path/to.png`
  generates the real set (and the Android/iOS ones) when there is artwork.
