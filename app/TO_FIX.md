# TO_FIX.md — the app shell

The open remainder of the 2026-08-24 audits (the fixed findings' record
lives in git history with the fixes themselves). Numbers kept from the
audit so old commit messages still resolve.

The 2026-08-28 batch closed everything actionable from a desk: #1, #2
(CSP + icon pipeline), #3, #4, #5, #7's safe half, #8–#15, #18, #19,
#21–#32, C4, and C5's gitignore half. What's left needs a device, a
feature, or time.

## Open

7. **`/chunk/app` → 302 through the custom scheme handler** — the safe
   half is in (`protocol.rs::bundle_redirect` resolves node 3xx whose
   `location` is a bundle path); whether raw redirects are delivered or
   followed on a real phone still needs device verification.
33. Chromium "tile memory limits exceeded" on the phone — soft failure,
    watch it; revisit only if content actually fails to draw.
- **L2 (platform): `RunEvent::Exit` is theater on a phone** — every
  practical exit skips it. Mitigated: the Suspended-flush closes the
  window to crash-only; the residual is accepted.
- **C5 (platform): FileProvider capture `<uses-permission>` lines** —
  deliberately absent until a capture feature lands (the manifest says
  so in place); adding CAMERA/RECORD_AUDIO with no feature would widen
  the permission surface for nothing.

## Device-test checklist (nothing here is provable on a desktop)

Swipe-away vs `RunEvent::Exit` race (expected: flush never runs — the
Suspended-flush covers it), live dark-mode toggle, predictive-back
animation with the back callback, real half-open window length on
cellular, the SAF save sheet on a real download, an external link
opening the system browser, a pasted invite link landing on the invite
page, `versionCode` in the next release's merged manifest (`app android`'s
formula — `app/Cargo.toml`'s version through `v0*10⁶+v1*10³+v2` — not gradle's
fallback 1), `readelf -l` showing `Align 0x4000` on the release `.so`,
the stripped APK's actual size (C4's ndkVersion pin), video playback
through the capped media range window (§3.2 — first play should start
promptly and re-request 206 windows), and #7's redirect delivery.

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
  phones, flow fixed with a pasted link; share/deep links/biometric/
  clipboard plugins refused): re-argue only if the constraint named in
  the verdict changes.
- **Notifications: answered, not refused** (2026-09-07) — see
  `docs/notifications.md`. The *plugin* stays refused, and for a better
  reason than before: bubbles are raised from Rust
  (`src-tauri/src/notify.rs`, `notify-rust`), so the webview gets no new
  IPC and the ACL stays `core:default`. The desktop no longer duplicates
  the honesty widget either — it stays up behind a tray
  (`src-tauri/src/tray/mod.rs`), so a notice is about something that happened
  while nobody was looking. And the phone's old "Never, until background
  work exists" is answered: the work is a **wake**, not a service —
  UnifiedPush delivers an empty POST, the app starts briefly, re-reads its
  views, speaks, and sleeps. No foreground service, no sticky notice, no
  held socket.

  **The device checklist.** Nothing below is provable at a desk — there is
  no NDK here, so none of the Android half has even been compiled, let
  alone run. Phase 9's device pass:

  - UP registration against a real ntfy: the picker, or the silence when no
    distributor is installed, and `push.json` landing on the node carrying
    this phone's address.
  - Uninstall the distributor, open the app: the next enrolment sends
    `push: null` and the wakes stop.
  - A wake with the app **killed**. The connector binds our service for five
    seconds and holds a ten-second lock; the doorbell takes one of its own.
    Does the pass finish, or does this want WorkManager after all?
  - The OS channel's bubble: one per kind, a second replacing the first, and
    the channel's name where a person meets it in Settings.
  - A click landing on the inbox — and on a **cold** start, where the tap is
    what launched the app and the webview may not be listening yet.
  - Battery over a week of family-normal traffic.
  - The Kotlin plugin moved 1.9.25 → 2.2.20 because every connector 3.x
    wants a kotlin-stdlib ≥ 2.0. That is the riskiest unverified line in the
    feature — it affects the whole Android build, not just this — so *does
    the app still build and run* is the first thing to check. If it goes
    badly, the fallback is to drop the library and speak the UnifiedPush
    intents directly: the spec is small and our wake decrypts nothing.
