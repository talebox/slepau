# App audit — the Tauri shell, 2026-08-24

A deep dive on the app (`app/`) after the first real phone install surfaced a
string of Android-only failures. Three parallel audits: the Rust core, the
bridge + packaging, and the web code as it behaves inside the webview.

Severity legend: **breaks-user** (a member hits it), **correctness** (wrong,
latent or narrow), **polish** (noise, bloat, DX).

## Fixed this session (kept for the record)

| # | What | Where | Root cause |
|---|------|-------|-----------|
| F1 | Login/Register buttons dead on Android — promise pending forever | `app/Cargo.toml`, `app/src-tauri/src/core.rs` | reqwest 0.13's rustls path always uses `rustls-platform-verifier`, which panics on Android without a JNI init nobody does. The `webpki-roots` feature is vestigial — nothing in reqwest reads it. Fixed with `.tls_backend_preconfigured(client::conn::tls_config())`: one TLS stack (webpki roots, ring) for the websocket and reqwest both. |
| F2 | Every gear grayed out on home, in-app | `app/src-tauri/src/http.rs::resolve` | Android's webview origin is `http://tauri.localhost`, not `localhost` — `resolve()` rejected every absolute URL the health probes produce, the bridge mapped that to 503, all gears read down. |
| F3 | Media island stuck on the spinner — list never arrives | `app/src-tauri/src/core.rs` (`Shell::handles`), `http.rs`, `commands.rs` | A token minted by login only reached the chunk handle (`shell.handle()`); the media wire kept dialing unauthenticated forever and its reads never answered. Token changes now reach every wire via `handles()`. |
| F4 | Notch eats taps; keyboard covers half the page | `gen/android/.../MainActivity.kt`, `AndroidManifest.xml` | Edge-to-edge (enforced on Android 15+) with nobody consuming window insets. Now: `ViewCompat.setOnApplyWindowInsetsListener` pads the content view by system bars + cutout + ime; `windowSoftInputMode="adjustResize"`. |

## Open — breaks-user

1. **`resolve()` prefix match can leak the token off-node.**
   `app/src-tauri/src/http.rs` — `url.strip_prefix(node)` accepts
   `https://home.talebox.dev.evil.com/x` and `https://home.talebox.dev@evil.com/x`
   for node `https://home.talebox.dev`, and `forward`/`fetch_bytes` attach
   `cookie: auth=<token>` to whatever survives. Security-shaped.
   *Fix: after `strip_prefix`, require `rest.is_empty() || rest.starts_with('/')`.*

2. **Android launcher icon is Tauri's stock placeholder.**
   `gen/android/app/src/main/res/mipmap-*/ic_launcher.png` is the Tauri "8"
   logo, hdpi is 49×49 (blurry upscale), and there is no `mipmap-anydpi-v26`
   adaptive set — Android 8+ legacy-masks it.
   *Fix: `cargo tauri icon app/src-tauri/icons/icon.png`.*

3. **The whole `gen/android` tree is gitignored.**
   `app/.gitignore` (`/src-tauri/gen`) — `AndroidManifest.xml`,
   `build.gradle.kts` and `MainActivity.kt` (which carries fix F4) are
   untracked; a fresh clone + `tauri android init` silently loses them.
   *Fix: track the source tree, keep ignoring build outputs and
   `keystore.properties`.*

4. **Share links copy `tauri://localhost/…`.**
   `web/apps/chunk/pages/Edit.svelte` (`share_live`/`share_static`),
   `web/apps/media/Details.svelte` ("copy link") — both build from
   `location`, which in-app is the webview origin. A share link no other
   device can open is not a share link.
   *Fix: build from the box's public door (server-supplied origin), never
   `location`, when the origin isn't http(s).*

5. **Invite link + QR minted on the webview origin.**
   `web/apps/auth/InviteLink.svelte` defaults `host = location.host` and pins
   `location.protocol` — an in-app admin mints a QR nobody can reach.
   `NodeInviteLink.svelte` falls back to `location.origin` *inside the invite
   JSON* when `addrs` is empty.
   *Fix: default from the node (as `NodeInviteLink` does with
   `invite.addrs[0]`), pin `https:` off-talebox; drop the `location.origin`
   fallback in-app.*

6. **`download` links are a silent no-op in the webview.**
   `web/apps/talebox/Home.svelte` ("Download my data") and
   `web/apps/media/Details.svelte` (`?raw=true`) — the shell delegator
   correctly skips `download` links, wry has no download handler registered,
   the tap does nothing.
   *Fix: register Tauri's download handler, or route through the bridge + a
   save dialog in-app.*

7. **The `/chunk/app` → 302 flow may not survive a custom scheme handler.**
   `app/src-tauri/src/protocol.rs` passes the node's 302 through and the
   comment claims the webview follows it — but redirects returned from
   `shouldInterceptRequest` / `WKURLSchemeHandler` / webkitgtk scheme handlers
   are generally delivered, not followed. Verify on a device before acting.
   *Fix (if confirmed): resolve node 3xx whose `location` is a bundle path in
   `front_door` itself.*

## Open — correctness

8. **`set_node` swaps node+cache before the generation bump.**
   `app/src-tauri/src/core.rs` — in the window before `start()` bumps
   `generation`, the old pumps still pass `is_current()`: old-node values land
   in the new node's cache, and an `Event::Token` saves the old node's token
   under the new node — the exact cross-node leak `token()`'s comment forbids.
   *Fix: bump the generation and shut old handles down before swapping.*

9. **`start()` is not serialized.**
   Two concurrent `node_set` calls can interleave: a delayed start A
   overwrites `self.core` with a retired-generation handle while start B's
   live core leaks without `shutdown()`.
   *Fix: a `tokio::Mutex` across `start()`, or CAS the generation before each
   handle store.*

10. **A pocket-refreshed token (`Event::Token`) never reaches media.**
    `core.rs` persists it but calls `set_token` on no handle; chunk's wire is
    already reconnecting on its own, media keeps the stale token until the
    next HTTP login. Same class as F3.
    *Fix: `set_token` on the media handle in the `Event::Token` arm.*

11. **The whoami guard doesn't guard the drain.**
    `client/src/conn.rs` — `draining` is set from `!signed_out` immediately;
    with an expired cookie every queued write sprays out as `public` and gets
    `Refused` before the whoami answer is read.
    *Fix: start `draining = false` while the probe is in flight; drain only
    once it answers as somebody.*

12. **The 20 s reply-sweep timer resets on every event.**
    `client/src/conn.rs` — the `select!` rebuilds `time::sleep(20s)` each
    pass, so on a chatty socket the `REPLY_TIMEOUT` sweep never fires and a
    dropped reply pends forever (`Handle::request` has no timeout of its own).
    *Fix: one pinned sleep (or `tokio::time::interval`) reset only when it
    fires.*

13. **`set_node` with a failing `Cache::open` leaves node and cache mismatched.**
    The node is persisted and swapped before the cache opens; on error the old
    node's cache keeps taking the new node's writes, and `flush_loop` persists
    them there.
    *Fix: open the new cache first; swap both only after success.*

14. **A failed `Journal::open` in `start()` strands the app silently.**
    Old cores are shut down first; on error there's a `warn!` and a bare
    return — no core, no media, status stuck, nothing retries.
    *Fix: emit a status event on this path; tear down only after the journal
    opens.*

15. **`queue()` claims durability with no core to journal into.**
    `commands.rs` replies "the journal has it, durably" when
    `shell.handle()` is `None` — the write lands in the `unset` node's cache
    and vanishes on the first `set_node`. Narrow (pre-first-run) but it is
    the exact lie the design forbids.
    *Fix: `Err("No node configured yet")` when there's no handle.*

16. **`app/dist` is never cleaned — dead hashes ship in the binary.**
    `scripts/app.nu::app_dist` only copies; verified 8 stale `home.*.js`
    hashes embedded vs 4 live ones. `frontendDist` is compile-time, so the
    bloat is permanent per release.
    *Fix: prune files no source produced this run.*

17. **Guest-page exclusion leaks `.br` twins.**
    `app.nu` skips `[html htm]` but `run.html.br`/`what.html.br`/`home.html.br`
    parse as extension `br` and shipped anyway; more broadly every `.br` twin
    is embedded though the asset resolver never negotiates brotli — roughly
    double the asset weight.
    *Fix: skip `*.br` in `app_dist`.*

18. **`bridge_fetch` throws on status 205 / 1xx.**
    `app/src/bridge.js` nulls the body only for 204/304; `new Response(body,
    {status: 205})` throws `TypeError`, sub-200 throws `RangeError` — the
    patched fetch rejects with a constructor error.
    *Fix: `[101, 103, 204, 205, 304]` as null-body, guard <200.*

19. **The patched `fetch` hijacks foreign absolute URLs by path alone.**
    `bridge.js` routes on `path_of(input)` — `fetch("https://example.com/media/x")`
    goes to the core and comes back a fabricated 503. Latent (nothing does
    this today).
    *Fix: bridge only relative inputs or ones on the page's/node's origin.*

20. **No CSP.**
    `tauri.conf.json` has `"csp": null` with `withGlobalTauri: true` — any
    HTML injection into rendered household content gets full IPC (`node_set`,
    `http_fetch` riding the stored cookie).
    *Fix: a real CSP; Tauri appends its ipc/asset sources itself.*

21. **Binary bodies over `bridge_fetch` are silently corrupted.**
    `http.rs` reads every reply with `.text()` (lossy UTF-8) into a `String`.
    A `r.blob()` caller would get mangled bytes with no error. Latent — no
    current caller.
    *Fix: base64 non-textual bodies (mirror of `body_base64`), or reject
    loudly.*

22. **A carried-but-silent stream is invisible and never retried.**
    `web/common/stores/socket.ts` — subscription requests carry no callback
    (no 15 s timeout), and CoreSocket never fires `close`, so the
    browser-world recovery (close → reconnect → re-request) can't run. An
    unanswered view request renders an island empty forever with a healthy
    status.
    *Fix: bounded re-request for subscriptions still holding no value after a
    timeout.*

23. **Clipboard writes claim success unconditionally.**
    `web/apps/chunk/pages/Edit.svelte`, `Conflicts.svelte` — fire-and-forget
    `writeText` + an unconditional "copied" toast; throws unhandled where
    `navigator.clipboard` is withheld. `InviteLink.svelte` already does it
    right.
    *Fix: `.then(ok, err)` like `InviteLink`.*

## Open — polish

24. **`RunEvent::Exit` shuts down only chunk's wire.** `lib.rs` — use
    `shell.handles()`.
25. **Connect failures log only at `debug!` while retrying forever.**
    `conn.rs` — `info!` the first failure per outage.
26. **Every front-door request gets the 300 s upload timeout.**
    `http.rs::fetch_bytes` — a wedged node pins an `<img>` for 5 minutes.
    Pick the timeout by method/path.
27. **`/auth` (no slash) falls through to the bundle's index.html.**
    `protocol.rs::is_node_path` requires a `/` after the service name.
28. **The 30 s socket grace churns a free CoreSocket.**
    `socket.ts` detaches idle sockets; each cycle re-dials, re-requests every
    view, and `bridge.js` warns "the app closed the bridge socket". Not a
    loop, but noise + an in-flight write straddling the grace gets rejected
    with "Connection released". Skip or lengthen the grace when
    `make_socket` was injected; log the close at debug.
29. **`bridge.test.js` and a redundant `bridge.js` ship inside the bundle.**
    `build.rs::copy_shell` copies `app/src/*` flat; the bridge is already
    `include_str!`'d.
30. **No `devtools` feature in release builds** — on a phone the console
    mirror is the only tool. Consider the feature behind a flag.
31. **`listen()` gives up after 2 s of polling** (`bridge.js`) — permanent,
    silent deafness for the page if the event API is late. Keep a slow retry.
32. **Unguarded `localStorage.setItem` in `web/apps/chunk/store.js::save`** —
    reads are try-wrapped, writes aren't. Also: settings don't follow the
    member across origins (real domain vs app), by construction.
33. **Chromium "tile memory limits exceeded" on the phone** — seen while the
    media island was still empty; the machine's hero SVG is the likely big
    raster. Soft failure (transient blank tiles). Watch it once the real
    fixes land; revisit only if content actually fails to draw.

## Verified fine (don't re-chase)

- `NODE_PATH`/`GUEST_PATH` twins match `routing::SERVICES`/`PAGES`;
  `bridge.test.js` pins both to `config/routes.toml`.
- Capabilities: `core:default` covers `listen`; custom commands aren't
  ACL-gated in Tauri 2.
- Version wiring: tauri.conf.json → `app/Cargo.toml` workspace version;
  gradle reads the CLI-generated `tauri.properties`.
- `usesCleartextTraffic=false` doesn't block an `http://` node — all node
  traffic rides rustls/reqwest, exempt from the Android policy.
- hosts.js under `tauri.localhost` → path-shaped `HOSTS`; `app_href` for
  `/app/...` stays relative; login/logout paths are bundle-served; no
  FormData to node paths; no `EventSource`/`window.open`/`target=_blank`;
  no service worker registers in-app; only Chunk/Media DBs open sockets and
  both pass `make_socket`.
- base64 chunking, console-mirror loop safety, header shapes, app label and
  theme, mipmap density set (files exist — contents are issue 2), bundled
  pages resolve their assets.
