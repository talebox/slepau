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
		capabilities/       core:default, for the one window
		icons/icon.png      placeholder — see "Icons"
		src/lib.rs          run(): state, window, commands, event pump
		src/main.rs         the desktop entry
		src/core.rs         Shell state: journal, cache, token, pending, events
		src/commands.rs     what the webview may ask for
		src/http.rs         the transport behind the bridge's fetch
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

## Commands

```nu
source scripts/source.nu

app_web              # yarn build in web/ (the same --public-url /web bundles)
app_dist             # assemble app/dist (shell + bundles, at the right URLs)
run_app              # app_web + app_dist + cargo tauri dev
run_app --node http://localhost --data .tmp/app
run_app --bundled    # build a real binary and run *that* (asset protocol)
stack_up / stack_down  # the throwaway node: auth + chunk + media + nginx :8123
build_app            # release bundle (deb + AppImage) under src-tauri/target
build_app_android    # APK; --debug for an unsigned sideload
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
  bundles are therefore mirrored into the same URL layout nginx serves in
  `config/nginx/sites/monolithic.conf`:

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
- **The core carries one stream; the rest are refused, not re-pointed.** A
  page can hold more than one `SocketDB`: chunk's editor pulls in
  `AllSelectable.svelte`, which brings media's store and its `/media/stream`.
  `make_socket` gives that one a socket that reports **open** (so `SocketDB`
  neither backs off nor sets `socket_status$` — one store shared by every
  `SocketDB` on the page, which would otherwise tell the member the *notes*
  lost their connection) but answers every request expecting a reply with
  `Err: The app doesn't carry media yet`. It is not quietly re-pointed at
  chunk's connection: every core message reaches every bridge socket, and two
  `SocketDB`s each numbering their ids from 1 would answer each other's
  requests. Every app's store must therefore pass `make_socket` — the ones
  that don't dial Tauri's own origin and die.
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
| `socket_send(text)` | nothing; replies arrive as `talebox://socket` |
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
| `talebox://socket` | a JSON `SocketMessage` **as text** |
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

## Data on disk

`tauri::Manager::path().app_data_dir()` (override with `TALEBOX_DATA`), which
on Linux is `~/.local/share/dev.talebox.app`:

```
node                      the configured home node, plain text
nodes/<node-slug>/journal the queue (append-only, fsync per append)
nodes/<node-slug>/cache.json
nodes/<node-slug>/token   owner-only file (client::secret::FileToken)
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
stack_up             # -> http://chunk.localhost:8123 (auth+chunk+media+nginx)
run_app --node http://chunk.localhost:8123 --bundled
xdg-open http://chunk.localhost:8123/chunk/app        # the guest door, same db
stack_down
```

`stack_up` does **not** write its own nginx config — it templates the one we
ship (`config/nginx/nginx.conf` + `sites/monolithic.conf`), substituting only
what has to differ: the listen port (so no sudo), the upstream ports (so a dev
stack on 4001-4003 can keep running), the web/media roots (the same `#MARKER`
comments `config/nginx/nginx.sh` substitutes for `run_nginx`), and unprivileged
temp paths. The substitutions land on copies under `.tmp/app_stack/`; unlike
`nginx.sh`, the stack never sed's the tracked files.

That is not tidiness, it's the lesson from a real bug. An earlier version of
`stack_up` hand-rolled a "minimal" config and omitted `include mime.types`, so
nginx served every `.js` as its built-in `default_type` (`text/plain`) and the
browser refused every module script — Firefox reports that as
`NS_ERROR_CORRUPTED_CONTENT`, which reads like a compression bug. The app never
noticed, because its assets come from Tauri's asset protocol; only the guest
door broke. A second config is a second thing to keep in sync, and the drift is
invisible from the door you happen to be testing. (If you hit it: hard-reload
afterwards, since the browser cached the bad responses under the same hashed
URLs.)

or a piece at a time, the old way:

```nu
run_nginx      # terminal 1  (monolithic layout on :80)
run_auth       # terminal 2
run_chunk      # terminal 3
run_app        # terminal 4  — node defaults to http://localhost
```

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
  so it hits the asset protocol and doesn't resolve. Media offline is a later
  journal consumer (see the plan); until then, images are a browser story.
- **Uploads.** `post_progress` uses `XMLHttpRequest` for progress reporting;
  the shim carries text bodies only, so uploads from inside the shell aren't
  wired up yet.
- **Icons.** `icons/icon.png` is a placeholder. `cargo tauri icon path/to.png`
  generates the real set (and the Android/iOS ones) when there is artwork.
