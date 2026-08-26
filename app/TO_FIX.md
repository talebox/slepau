# TO_FIX.md — the app shell

The open remainder of the 2026-08-24 audits (the fixed findings' record
lives in git history with the fixes themselves). Numbers kept from the
audit so old commit messages still resolve.

## Security-shaped

1. **`resolve()` prefix match can leak the token off-node.**
   `app/src-tauri/src/http.rs` — `url.strip_prefix(node)` accepts
   `https://home.talebox.dev.evil.com/x` and `…dev@evil.com/x` for node
   `https://home.talebox.dev`; `forward`/`fetch_bytes` attach
   `cookie: auth=<token>` to whatever survives.
   *Fix: after `strip_prefix`, require `rest.is_empty() || rest.starts_with('/')`.*
2. **No CSP** (#20). `tauri.conf.json` has `"csp": null` with
   `withGlobalTauri: true` — HTML injection into rendered household
   content gets full IPC (`node_set`, `http_fetch` riding the stored
   cookie). *Fix: a real CSP; Tauri appends its ipc/asset sources itself.*

## Breaks-user

2. **Android launcher icon is Tauri's stock placeholder**, hdpi blurry,
   no adaptive set. *Fix: `cargo tauri icon app/src-tauri/icons/icon.png`.*
3. **The whole `gen/android` tree is gitignored** (`/src-tauri/gen`) —
   the manifest, gradle and `MainActivity.kt` (which carries real fixes)
   are untracked; a fresh clone + `tauri android init` silently loses
   them. *Fix: track the source tree, keep ignoring build outputs and
   `keystore.properties`.*
4. **Share links copy `tauri://localhost/…`.** chunk `Edit.svelte`
   (`share_live`/`share_static`), media `Details.svelte` — built from
   `location`, which in-app is the webview origin. *Fix: build from the
   box's public door, never `location`, when the origin isn't http(s).*
5. **Invite link + QR minted on the webview origin.**
   `web/apps/auth/InviteLink.svelte` defaults `host = location.host`;
   `NodeInviteLink.svelte` falls back to `location.origin` inside the
   invite JSON when `addrs` is empty. *Fix: default from the node, pin
   `https:` off-talebox; drop the in-app fallback.*
7. **`/chunk/app` → 302 may not survive a custom scheme handler** —
   redirects from `shouldInterceptRequest`-class handlers are generally
   delivered, not followed. Verify on a device; if confirmed, resolve
   node 3xx whose `location` is a bundle path in `front_door` itself.

## Correctness

8. **`set_node` swaps node+cache before the generation bump**
   (`core.rs`) — old pumps pass `is_current()` in the window; an
   `Event::Token` can save the old node's token under the new node.
   *Fix: bump the generation and shut old handles down before swapping.*
9. **`start()` is not serialized** — two concurrent `node_set` calls
   can interleave and leak a live core without `shutdown()`.
   *Fix: a `tokio::Mutex` across `start()`.*
10. **A pocket-refreshed token (`Event::Token`) never reaches media**
    (`core.rs`) — persisted, but `set_token` is called on no handle.
    *Fix: `set_token` on the media handle in the `Event::Token` arm.*
11. **The whoami guard doesn't guard the drain** (`client/src/conn.rs`)
    — with an expired cookie every queued write sprays out as `public`
    and gets `Refused` before the whoami answer is read.
    *Fix: start `draining = false` until the probe answers as somebody.*
12. **The 20 s reply-sweep timer resets on every event** (`conn.rs`) —
    on a chatty socket the `REPLY_TIMEOUT` sweep never fires; a dropped
    reply pends forever. *Fix: one pinned sleep or `interval`.*
13. **`set_node` with a failing `Cache::open` leaves node and cache
    mismatched** — the old node's cache keeps taking the new node's
    writes. *Fix: open the new cache first; swap both after success.*
14. **A failed `Journal::open` in `start()` strands the app silently**
    — `warn!` and a bare return; nothing retries, status stuck.
    *Fix: emit a status event; tear down only after the journal opens.*
15. **`queue()` claims durability with no core to journal into**
    (`commands.rs`) — replies "the journal has it, durably" when
    `shell.handle()` is `None`. *Fix: `Err("No node configured yet")`.*
18. **`bridge_fetch` throws on status 205 / 1xx** (`bridge.js`) —
    *fix: `[101, 103, 204, 205, 304]` as null-body, guard <200.*
19. **The patched `fetch` hijacks foreign absolute URLs by path alone**
    (`bridge.js`). Latent. *Fix: bridge only relative inputs or ones on
    the page's/node's origin.*
21. **Binary bodies over `bridge_fetch` are silently corrupted**
    (`http.rs` reads every reply with `.text()`). Latent — no current
    caller. *Fix: base64 non-textual bodies, or reject loudly.*
22. **A carried-but-silent stream is invisible and never retried**
    (`web/common/stores/socket.ts`) — subscription requests carry no
    timeout and CoreSocket never fires `close`; an unanswered view
    request renders an island empty forever with a healthy status.
    *Fix: bounded re-request for subscriptions holding no value.*
23. **Clipboard writes claim success unconditionally** (chunk
    `Edit.svelte`, `Conflicts.svelte`) — *fix: `.then(ok, err)` like
    `InviteLink`.*
- **L2 (platform): `RunEvent::Exit` is theater on a phone** — every
  practical exit skips it. Mitigated: the Suspended-flush closes the
  window to crash-only; the residual is accepted.

## Polish

24. `RunEvent::Exit` shuts down only chunk's wire (`lib.rs`) — use
    `shell.handles()`.
25. Connect failures log only at `debug!` while retrying forever
    (`conn.rs`) — `info!` the first failure per outage.
26. Every front-door request gets the 300 s upload timeout
    (`http.rs::fetch_bytes`) — pick the timeout by method/path.
27. `/auth` (no slash) falls through to the bundle's index.html
    (`protocol.rs::is_node_path`).
28. The 30 s socket grace churns a free CoreSocket (`socket.ts`) —
    skip or lengthen the grace when `make_socket` was injected.
29. `bridge.test.js` and a redundant `bridge.js` ship inside the bundle
    (`build.rs::copy_shell`).
30. No `devtools` feature in release builds — on a phone the console
    mirror is the only tool. Consider the feature behind a flag.
31. `listen()` gives up after 2 s of polling (`bridge.js`) — keep a
    slow retry.
32. Unguarded `localStorage.setItem` in chunk `store.js::save`; settings
    don't follow the member across origins, by construction.
33. Chromium "tile memory limits exceeded" on the phone — soft failure,
    watch it; revisit only if content actually fails to draw.
- **C4 (platform): the ~100 MiB release APK is one unstripped `.so`** —
  ~75 MB is debug info AGP failed to strip (no `ndkVersion` pinned).
  Stripped estimate ~27 MB. *Fix: pin `ndkVersion`, or
  `-C strip=debuginfo` for android builds.*
- **C5 leftovers (platform):** FileProvider capture needs
  `<uses-permission>` lines before `<input capture>` ever works;
  gen-level `.gitignore` lists the template name `key.properties`
  instead of `keystore.properties`.

## Device-test checklist (nothing here is provable on a desktop)

Swipe-away vs `RunEvent::Exit` race (expected: flush never runs — the
Suspended-flush covers it), live dark-mode toggle, predictive-back
animation with the back callback, real half-open window length on
cellular, the SAF save sheet on a real download, an external link
opening the system browser, a pasted invite link landing on the invite
page, `versionCode` in the next release's merged manifest (7004-class,
not 1), `readelf -l` showing `Align 0x4000` on the release `.so`.

## Verified fine (don't re-chase)

- Upload spool across kills; weeks-asleep token expiry (whoami →
  `SignedOut` → journal gates → login remints); rotation doesn't tear
  down the Rust window.
- `NODE_PATH`/`GUEST_PATH` twins pinned to `config/routes.toml` by
  `bridge.test.js`; capabilities stay `core:default`; version wiring
  tauri.conf → workspace; `usesCleartextTraffic=false` doesn't block an
  `http://` node (rustls is exempt).
- hosts.js under `tauri.localhost` → path-shaped `HOSTS`; `app_href`
  stays relative; no FormData to node paths; no service worker
  registers in-app; only Chunk/Media DBs open sockets, both pass
  `make_socket`.
- The token never enters the webview cookie jar
  (`shouldInterceptRequest` responses don't populate it).
- Native-capability verdicts (opener/downloads adopted; QR plugin
  rejected — MLKit-via-Play-Services decoder, dead on de-googled
  phones, flow fixed with a pasted link; share/notifications/deep
  links/biometric/clipboard plugins refused): re-argue only if the
  constraint named in the verdict changes.
