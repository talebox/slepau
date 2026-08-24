# The app on Android — lifecycle, platform, native capabilities (2026-08-24)

`docs/app_audit.md` was bug triage after the first phone install. This is the
layer under it: what Android actually tells the app and when, what the
platform config ships, and which native capabilities are worth adopting.
Three parallel audits, verified against the locked stack (tauri 2.11.5,
tauri-runtime-wry 2.11.4, tao 0.35.3, wry 0.55.1 — registry sources diffed
pristine against the `.crate` archives).

Severity legend as before: **breaks-user**, **correctness**, **security**,
**polish**, **info**.

## The lifecycle map (verified in code)

What the generated Kotlin calls, what tao does with it, and what survives to
`app.run(|app, event| …)` in `lib.rs`:

| Kotlin (`gen/android/…`) | tao | reaches Rust as |
|---|---|---|
| `Rust.create()` | loop-thread spawn | — (before `run`) |
| `Rust.start()` / `Rust.stop()` | toggles an internal `running` flag | **swallowed — onStop is not hookable** |
| `Rust.pause()` (onPause, via ProcessLifecycleOwner — real backgrounding) | `Suspended` | `RunEvent::WindowEvent { event: WindowEvent::Suspended }` (mobile-only variant) |
| `Rust.resume()` (first one after create is swallowed by tao) | `Resumed` | `RunEvent::WindowEvent { event: WindowEvent::Resumed }` |
| `Rust.onActivityDestroy()` | `Destroyed` → last window → exit | `RunEvent::Exit` — **rarely granted on a phone** (see L2) |

**`RunEvent::Resumed` is dead code on this stack, on every platform.** It is
emitted only on `Event::NewEvents(StartCause::Poll)`, which requires
`ControlFlow::Poll`, which nothing in tauri-runtime-wry ever sets (verified:
zero matches; the control flow resets to `Wait` every iteration). The two
hooks Android actually delivers are the mobile `WindowEvent`
`Suspended`/`Resumed` pair. onPause is the **last reliable signal** before
freeze/kill; past it, expect nothing.

## Fixed this session

| # | What | Where |
|---|------|-------|
| P1 | The resume→poke fix from earlier today rode `RunEvent::Resumed` — an event that never fires (above). Re-wired to the mobile `WindowEvent::Resumed`; and `WindowEvent::Suspended` now flushes the cache — the flush `RunEvent::Exit` promised but on a phone never got to run. | `app/src-tauri/src/lib.rs` |
| L1 | `last_received` in `session()`: any received frame proves the wire; `Poke` and the 20 s sweep reconnect immediately past `WIRE_SILENT` (45 s — two missed node pings plus slack). The resume poke is now the thaw fix it was meant to be. | `client/src/conn.rs` |
| L5 | `post_bytes` rides a size-scaled `time::timeout` (30 s + 1 s per 32 KiB) → `Posted::Unreachable` → the existing retry machinery. A freeze mid-POST can't wedge the photo lane anymore. | `client/src/conn.rs` |
| L3 | `replay_pending` puts the journal's pending entries back on top of the in-memory cache on every core start (uploads skipped, raw values) — `cached()`'s reopen promise now holds across a kill inside the flush window. | `app/src-tauri/src/core.rs` |
| L4 | Tracked `MainActivity.kt` captures the webview via the `onWebViewCreate` seam and registers an `OnBackPressedCallback`: `canGoBack()` → `goBack()`, else `moveTaskToBack(true)`; `enableOnBackInvokedCallback` declared. Tradeoff taken: always-enabled callback degrades the predictive back-to-home animation. | `gen/android` (tracked) |
| L6 | The bridge remembers the last `/app…` path (`talebox:last_path`, localStorage, `/login`–`/logout` never saved) on push/replace/popstate; `open_notes` lands there on reopen. | `app/src/bridge.js`, `app/src/shell.js` |
| C1 | `app android` writes `gen/android/app/tauri.properties` from `app/Cargo.toml` every build (0.7.4 → versionCode 7004, Tauri's own formula). Root cause: the CLI can't resolve `version.workspace = true`, so it never wrote the file itself. Verify versionCode in the next release's merged manifest. | `scripts/app.nu` |
| C2 | Target-scoped `CARGO_TARGET_<TRIPLE>_RUSTFLAGS = -C link-arg=-Wl,-z,max-page-size=16384` for the four android triples. Verify `readelf -l` shows `Align 0x4000` on the next release `.so`. | `scripts/app.nu` |
| C3 | `fullBackupContent` + `dataExtractionRules` exclude `device.key` and the whole `nodes/` dir (cloud backup *and* device transfer); the plain `node` address rides along. | manifest, `res/xml/` |
| C4 | `ndkVersion` pinned in gradle so AGP's release strip actually runs (≈75 MB of debug info off the APK; symbols stay on disk). | `gen/android/app/build.gradle.kts` |
| C5 | Dark-scheme webview background (`#152017`) + `windowSplashScreenBackground` (v31) kill the white flash; leanback/TV bits dropped; dead `activity_main.xml` deleted; `keystore.properties` gitignored at the gen level; FileProvider capture-permission note added. Still to device-test: live dark-mode toggle, predictive-back animation. | `gen/android` (tracked) |
| — | **Opener + navigation guard** adopted: `.on_navigation` keeps the webview on its own origin, everything else opens in the system browser via `tauri-plugin-opener` (Rust-side, zero ACL growth). | `app/src-tauri/src/lib.rs` |
| — | **Downloads** adopted: the bridge intercepts `a[download]` on node paths → Rust `download` command fetches with the core's token → dialog save sheet (SAF `content://` on Android) → fs plugin writes it. Desktop keeps `on_download` for everything else. Device-test the SAF sheet. | `bridge.js`, `commands.rs`, `http.rs`, `lib.rs` |
| — | **The join flow** fixed without the QR plugin (see the amended verdict below): the first-run field now accepts a pasted enrollment link — origin configures the core, the rest lands on the login app's invite page — and the front door routes `/login/…` to the login SPA the way nginx's `login_location` does (it used to fall back to the first-run screen and eat the invite). | `app/src/shell.js`, `app/src-tauri/src/protocol.rs` |

## Lifecycle — open findings

### L1. Half-open socket after freeze-thaw reads as "Online" for minutes — **breaks-user**

Android 12+ freezes cached apps: tokio stops whole, NATs forget the TCP
flows. On thaw, if the server's FIN arrived the wire reconnects instantly —
but the common case (NAT timeout) leaves a **half-open socket**. The 20 s
sweep *sends* a ping, and a write into a dead connection succeeds into the
kernel buffer; `session()` tracks no pong and no read-idleness, `inflight`
is typically empty, so nothing sweeps. Detection waits on TCP retransmission
give-up — minutes of `Status::Online` with reads hanging to their 30 s
timeout. The in-session `Poke` is explicitly a no-op (`conn.rs` ~L1002), so
even the corrected resume poke doesn't cut this short.

*Fix:* track `last_received: Instant` in `session()`; on `Poke` and on each
sweep tick, `elapsed() > ~45 s` (server pings every 20 s) →
`Exit::Reconnect { now: true }`. This is what makes P1's poke the thaw fix
it was meant to be. Timers themselves are benign — tokio's `Instant` is
monotonic and freeze-safe; the token-cliff math is wall-clock and also fine.

### L2. `RunEvent::Exit` is theater on a phone — **correctness** (mitigated by P1)

The only path to it is onDestroy → fire-and-forget pipe write → the loop
thread winning a race against the kill. Every practical exit (home →
cached → freezer → SIGKILL; swipe-away; crash) skips it. What's actually at
risk is only the cache (journal, spool and token all fsync at write time):
a ≤10 s window of received values and queue-time mirrors since the last
`flush_loop` tick. P1's Suspended-flush closes the window to crash-only.

### L3. The cache hole can show a member their own edit undone — **correctness**

Kill inside the flush window → reopen offline → the journal still holds the
edit (it will drain), but `cached()` serves the pre-edit value
(`core.rs` ~L296; `Cache::overlay` exists in the client crate and has zero
call sites in the shell). The member re-types from stale text, both writes
carry the same stale `base`, and the node mints a conflict — the member
conflicts with themselves. *Fix:* on `start_inner`, replay the journal's
pending entries into the in-memory cache before spawning the core. With P1
the residual window is crash-only, but the replay is what makes the
doc-comment's promise ("what you typed offline is what you see on reopen")
actually true.

### L4. Back always backgrounds the app — **breaks-user**

`TauriActivity.kt` sets `handleBackNavigation = false`, so Wry's
canGoBack→goBack callback is **never registered** and no back event reaches
Rust (verified: no other back code exists in tauri/wry at these versions).
System default applies: the task moves to back. A member three levels deep
in media presses back and the app vanishes — while the SPA's history is real
(the bridge wraps `pushState`, Chromium's back-forward list includes those
entries; `canGoBack()` would have worked). *Fix:* in the tracked
`MainActivity.kt`, register an `OnBackPressedCallback`:
`webView.canGoBack() → goBack()`, else `moveTaskToBack(true)`. Device-check
the predictive-back animation once (targetSdk 36 turns it on by default).

### L5. `post_bytes` has no timeout — a freeze mid-POST wedges the photo lane — **correctness**

Raw TCP, `write_all` + `read_to_end`, no `time::timeout` (only `connect`
has one). Thaw with the flow dead → `read_to_end` blocks indefinitely,
`uploading` stays true, photos stop draining until the *websocket* happens
to die. Notes drain fine (separate lane) — photos silently stall. *Fix:*
size-scaled `time::timeout` around the post → `Posted::Unreachable` → the
existing retry machinery.

### L6. Process death loses the member's place — **polish**

Cached kill → return is a full cold boot to `/` (no savedInstanceState use,
webview state never saved, `lib.rs` always loads index). The bridge already
wraps `pushState`/`replaceState` — persist the path to webview
`localStorage` there; on boot, if at the root with a saved path, restore it
(skip login/logout paths). No IPC needed.

### Lifecycle — verified fine (don't re-chase)

- **Upload spool across kills**: every kill point traced (orphan spool bytes
  swept at boot; mid-POST kill re-posts with `retry=true`, media's `by_hash`
  dedups; bytes freed only after the covering seal). Covered by lib tests.
- **Weeks-asleep token expiry**: wake → whoami answers `public` →
  `SignedOut` → drain gated, writes stay journaled → honesty widget says
  "sign in to sync" → login remints → immediate reconnect → drain. No stuck
  state; only L1 can delay the discovery.
- Rotation doesn't tear down the Rust window (manifest `configChanges` +
  tao skips `Destroyed` on config change). tao swallows the first
  `resume()` after create — boot logic must not live in the Resumed hook
  (it doesn't; `setup` owns boot).

## Platform config — open findings

### C1. Every release ships as `versionCode=1` — **breaks-user**

`build.gradle.kts` reads `tauri.properties` with a fallback of `1`/`1.0`;
the file doesn't exist, and the merged manifest of the actual release build
confirms `versionCode="1"` (should be 7004 for 0.7.4). No downgrade
protection, indistinguishable builds, and any future store upload after the
first would be rejected. The prior audit's "verified fine" was from reading
gradle, not the build output. *Fix:* find why the CLI isn't writing
`tauri.properties`; belt-and-braces, have `app android` (`scripts/app.nu`)
write it from `app/Cargo.toml` before invoking the build.

### C2. Native lib is 4 KB-page-aligned — dead on 16 KB-page devices — **breaks-user**

`readelf -l` on the release `.so`: every LOAD segment `Align 0x1000`. Built
with NDK r27c where 16 KB is opt-in. Android 15+ devices booting with 16 KB
pages (shipping; Play requires 16 KB for targetSdk 35+ updates) won't load
the library at all. *Fix:* NDK r28+, or
`RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"` for the android
targets in `android_env`. Verify `Align 0x4000`.

### C3. Auto-backup clones the device identity — **security**

No `android:allowBackup` (default **true**), no exclusion rules. A
device-to-device transfer (the normal "new phone" path, no size quota)
clones `device.key` — minting exactly the duplicate identity its own
doc-comment forbids — and carries the auth token along. *Fix:*
`dataExtractionRules` (31+) + `fullBackupContent` (≤30) excluding at
minimum `device.key` and `nodes/*/token`; arguably journal/spool too
(re-syncable). The manifest is tracked, so the fix survives regeneration.

### C4. The ~100 MiB release APK is one unstripped `.so` — **polish**

102 MB of it is the library; ~75 MB of that is debug info AGP failed to
strip (no `ndkVersion` pinned → release `stripDebugSymbols` never ran), and
it's *full* debug info, not the `line-tables-only` the profile asks for
(prebuilt std's debuginfo surviving LTO). Loadable code is ~23 MB, of which
~14 MB is the embedded `app/dist`. Stripped estimate: **~27 MB APK**. The
"universal" flavor already contains only arm64 (`app android` defaults
`--targets aarch64`), so ABI splits buy nothing today. *Fix:* pin
`ndkVersion` so AGP strips (keeping symbols on disk for symbolization), or
`-C strip=debuginfo` for android builds. Prior audit #16/#17 (stale hashes,
`.br` twins) are confirmed fixed.

### C5. Smaller platform items

- **Dark mode**: theme is DayNight, the web CSS implements dark, targetSdk
  36 derives `prefers-color-scheme` automatically — but `uiMode` in
  `configChanges` means no recreation on toggle; historically the exact
  combo that leaves a webview stuck in the old scheme. **Device-test a live
  toggle.** (`isAlgorithmicDarkeningAllowed` is not needed — that's for
  pages *without* dark CSS.)
- **Launch flash**: default splash (fine, DayNight-correct), but the
  webview's default background is white until first paint — a white flash
  in dark mode. Fix in tracked code: `webView.setBackgroundColor(...)` in an
  `onWebViewCreate` override; optionally `windowSplashScreenBackground` to
  the launcher bg (`#152017`).
- **TV bits**: leanback feature + `LEANBACK_LAUNCHER` category are template
  defaults advertising a touch-only app to TVs. Drop unless intended.
- **Predictive back**: no `enableOnBackInvokedCallback`; targetSdk 36
  defaults it on under Android 16. Wry's (unregistered — L4) callback
  pattern is compatible; animation-only degradation. Fold into L4's fix.
- **FileProvider** serves `<input type=file capture>` temp files; the
  runtime asks CAMERA/RECORD_AUDIO but the manifest declares neither, so
  future capture use silently auto-denies until the `<uses-permission>`
  lines exist. Note for the file.
- **`layout/activity_main.xml`** is the template's dead "Hello World" —
  referenced by nothing; deleting it also drops constraintlayout from R8's
  keep set.
- **Signing**: verified sane — `keystore.properties` gitignored and
  regenerated per build from `keys/apk-release.*` (escrowed). Add
  `keystore.properties` to the gen-level `.gitignore` too (it lists the
  template name `key.properties` — a mismatch), defense in depth.
- **`generated/*.kt` is NOT tracked** (`gen/android/app/.gitignore`) — the
  CLI rewrites it per build. Platform patches go in tracked
  `MainActivity.kt` / manifest / gradle / res, never in `generated/`.

## Native capabilities — verdicts

The rule that decided every row: the capabilities file stays `core:default`
unless a capability pays rent a webview API or tracked-tree patch can't.
Plugins used **from Rust only** don't touch the ACL at all — capabilities
gate webview→plugin IPC, not Rust-side calls.

| Capability | Verdict | Why, in one line |
|---|---|---|
| Opener + navigation guard | **Adopt now** | Today an external link in any note navigates the whole webview away — no address bar, no way home. `on_navigation` allowlist + Rust-side `open_url`, ~15 lines, zero ACL growth. |
| Downloads (audit #6) | **Adopt now** | wry has zero Android download support (verified — no `setDownloadListener` exists). Bridge intercepts `a[download]` → Rust `fetch_bytes` (token stays in Rust) → dialog plugin's SAF save sheet → fs plugin writes the `content://` URI. No permissions, no ACL growth; un-breaks the exit hatch Home promises as a right. |
| QR scan for joining | **Rejected — decoder check failed; flow fixed without it** | The decoder check the verdict asked for came back bad: the plugin's android side depends on `com.google.android.gms:play-services-mlkit-barcode-scanning` — MLKit **via Google Play Services**, dead on de-googled phones and a proprietary runtime dep. The broken-shaped part of the flow (an invited phone couldn't reach `/login/invite?i&s` at all) is fixed in the tracked tree instead: the first-run field accepts the pasted enrollment link — the same URL the admin's QR encodes — and the front door now routes it to the login app's invite page. Scanning the QR with the phone's own camera app hands the link to paste. Revisit only if a zxing-based (bundled-decoder) plugin appears. |
| Share INTO the app | **Later** | The flagship demo of "core owns the bytes" (SEND intent → spool → grey check → drains), but the in-app picker covers the flow today. Build when a member asks. Pure Kotlin+JNI, no plugin worth the dep. |
| Notifications | **Never, until background work exists** | Nothing can fire while frozen; foregrounded, it duplicates the honesty widget two centimeters away, plus a permission prompt. If a WorkManager drain is ever built, "your writes landed" rides in with it — never alone. |
| Background drain | **Nothing now** | "Drain on next open" is the design, not a workaround — the journal makes the gap safe, merely not instant. If ever: WorkManager one-shot on connectivity, enqueued from onPause when pending>0 — but it creates a second entry point into the core with a locking story against a live app. Wait for a real complaint. |
| Deep links | **Never (App Links) / not now (scheme)** | App Links are structurally impossible: the plugin wants a build-time host and each household's node is self-hosted — no host to declare, no wildcard allowed. A custom scheme would fork the QR format the browser path needs. QR scanning solves the actual job. |
| Share OUT | **Later, probably never** | Clipboard copy is the blessed pattern; the only sheet plugin is community. If ever wanted for files, the manifest's FileProvider + ~40 lines of `ACTION_SEND` beats the dep. Prereq regardless: links minted on the node's door, not the webview origin (audit #4/#5). |
| Biometric | **Never** | The plugin is a yes/no gate, not Keystore-bound decryption — theater in front of a sandboxed file whose theft already requires owning the device. Verified the token never enters the webview cookie jar (`shouldInterceptRequest` responses don't populate it); the file is the only copy. |
| Clipboard plugin | **Never** | `navigator.clipboard` works (`*.localhost` is a secure context). Audit #23 is a two-line `.then(ok, err)` fix. |
| Haptics / keep-screen-on / status-bar plugins | **Never (for now)** | No interaction asks; when one does: `VIBRATE` + `navigator.vibrate`, `FLAG_KEEP_SCREEN_ON` in MainActivity, `themes.xml` — one-liners in the tracked tree, no plugins. |

## Priorities

Ordered by user pain per line of code:

1. **L1 + L5 — prove the wire on thaw** (`client/src/conn.rs`): read-idleness
   check on poke/sweep + a timeout around `post_bytes`. Kills the
   minutes-long fake-Online and the wedged photo lane after every
   background trip — the single most felt bug class on a phone.
2. **C1 + C2 — versionCode wiring and 16 KB alignment** (`scripts/app.nu`,
   gradle): both are ship-blockers in waiting; C2 is dead-on-arrival on new
   devices, C1 blocks any store future and all downgrade protection.
3. **L4 — back walks the SPA** (tracked `MainActivity.kt`): one callback;
   the app stops vanishing under the most-pressed button on the platform.
4. **C3 — backup exclusions** (manifest): three lines before the first "new
   phone" restore mints a duplicate device identity.
5. **Opener + Downloads + QR** (in that order): the three adopt-nows above.
6. **L3 + L6 — journal replay into the cache, route restore**: honesty on
   reopen; small, contained.

All six rows above are done (see "Fixed this session"); QR resolved as a
tracked-tree fix after the plugin failed its decoder check.

Device-test checklist while any of this is in hand: swipe-away vs
`RunEvent::Exit` race (expected: flush never runs — P1 covers it), live
dark-mode toggle, predictive-back animation with the L4 callback, real
half-open window length on cellular, the SAF save sheet on a real download,
an external link opening the system browser, and a pasted invite link
landing on the invite page.
