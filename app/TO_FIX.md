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
cellular, the SAF save sheet on a real download **and the size the file then
reads** (the rescan `Media.kt` calls after the write is closed — see below),
an external link opening the system browser, a pasted invite link landing on
the invite page, `readelf -l` showing `Align 0x4000` on the release `.so`,
the stripped APK's actual size (C4's ndkVersion pin), video playback
through the capped media range window (§3.2 — first play should start
promptly and re-request 206 windows), and #7's redirect delivery.

**The television (2026-11-21).** The manifest now declares the app
TV-installable (`touchscreen`/`faketouch` and `software.leanback`, all
`required="false"`), gives `MainActivity` a `LEANBACK_LAUNCHER` filter and a
320×180 `android:banner` (`docs/vidni.md` §1), and the stage's controls are
pressed with the page's own keymap (`Vidni.svelte`'s `remote_key`,
`vidni.js::remote_act`), Android consuming the D-pad before the WebView and
replaying it through the bridge (`MainActivity.dispatchKeyEvent`, the pixel
lane's `remote` checkpoint — structural only, in chromium, with synthesized
keys). A Google TV / Android TV owes what a desk cannot say:

- **The app appears on the TV home row**, with the rendered banner at the
  launcher's own crop, and **opens when its tile is pressed** — that is
  `LEANBACK_LAUNCHER` and `android:banner` surviving a real launcher, not a
  merged manifest.
- **A real remote drives the room**: `←`/`→` are the timeline (a session's
  previous/next item, else the start and +10 s), the centre button is the
  transport's **play/pause**, and `↑`/`↓` do **nothing** (the owner,
  2026-11-30); a *held* centre is §7.10's way out. That the D-pad reaches
  `MainActivity.dispatchKeyEvent`, that the bridge's `talebox://key` replay
  lands as the page's `keydown`/`keyup`, that a short press reads as one press
  and not two, and whether a remote sends `KEYCODE_MEDIA_PLAY_PAUSE` at all are
  exactly the assumptions the desk could not check.
- **Nothing on the screen needs a pointer**: no control is reachable only by
  touch or hover anywhere in the screen pose, including a note's hairline
  transport and any sheet opened over the stage (§7.10's way out, when it
  lands).
- **A no-session television** reaches the shell's own entry screen
  (`app/src/index.html`) with its buttons ringed and reachable — the family key
  field is a keyboard's, so what a remote can do there is worth seeing before
  §7.9's pairing code exists.
- **Doze and the socket**: whether a screen's socket survives a television's
  sleep (`docs/vidni.md` §8 — a frozen screen misses a cast).

**The richer bubbles (2026-10-09).** The record now carries a group, a room,
a tail and an image path (`docs/notifications.md`, "The record"); what a desk
asserts is the shape, so a phone still owes: a chat bubble that expands into
the room's last few messages under each speaker's name; a collapsed shade
that groups the rooms and shows the summary while an update stands apart; a
second message in a spell re-texting without a second buzz; and a picture
showing on the lock screen through the FileProvider content URI — which is
the one thing that may simply not render if SystemUI will not read the grant,
and the fallback is a line with no image rather than a broken one.

**The sender's face (2026-10-09).** A conversation bubble now wears **one**
face — the sender's — instead of the letter chip Android invents for a
`Person` with no icon, and no second app glyph stands beside it (the status
bar's `ic_notice` mark is unchanged). What a desk asserts is the shape: every
sender `Person` carries an icon from the record's `face` or the bundled
`res/drawable/ic_face.xml`, the sender's own face is the bubble's large icon,
and the Kotlin dials no URL (`app/src/doorbell.test.js`). A phone owes:

- **With a room whose speaker has a profile picture**: pull the shade down and
look at the chat bubble's one face — it is the speaker's photo, not a letter
chip. **Tap nothing else and look beside it**: no second app glyph stands next
to the face (the status bar's `ic_notice` mark is the only other mark).
- **With a speaker who has no picture** (or a box that would not answer the
roster): the same bubble wears our neutral avatar — the same one every time,
and readable in both light and dark mode.
- **Tap the bubble to expand it**: every tail line wears **its own sender's**
face — the photo where that sender has one, the default where not — never one
face for the whole room.
- A speaker's photo rides the **same FileProvider content URI** an image does;
if faces render blank while message images render, the grant is the suspect,
and a picture that would not load is a line with the default face rather than a
broken one.

**Who the phone thinks you are (2026-10-16).** A `MessagingStyle`'s user
person is the phone's **owner**, and Android draws a reply typed into the shade
as that person's — so the record now carries the member's own name, off the
claims this device cached for `/auth/user` (`notify::member`, `Notice::me`),
and the owner's identity is never the newest speaker's. The box's own words
wear her lyre, not the disc of her name (`notify::marks::worn`,
`Notice::mark`). A desk asserts the shape (the record's `me`/`me_face`/`me_mark`,
the transcript's `role` deciding `by_box`, `mark`'s `kind: lyre`, and the
web's own lyre paths in the Kotlin, `scripts/gates/marks_draw.py`). A phone
owes:

- **Type a reply into a room's bubble and send it**: the words that appear
  under it are **yours** — your name, your face — and not the name and face of
  whoever else spoke. (A reply that lands takes the bubble down, so this is
  read in the moment the shade renders the reply, before the bubble goes.)
- **Look at a room whose newest line is the box's** (Lyra answered): the
  bubble's own avatar is **her lyre**, stroked and not a plate — the same
  drawing her messages wear in the app, and readable on both the light and the
  dark shade. Its ink is the shade's own foreground, so it should never come
  out invisible on one of the two.
- **Expand the bubble**: every line the box spoke wears her lyre; every person's
  line keeps their own photo or disc; a line that names nobody keeps our
  neutral avatar.

**Reading a room from its bubble (2026-10-08).** A room's bubble now carries
two actions, `Reply` first and `Mark as read` behind it (`@string/notice_read`,
`res/drawable/ic_read.xml`),
and what a desk asserts is the shape — the read action on a room's bubble and never
on the group's header, the record's own `id` and its `node` on the intent, a
receiver declared for it, and `Wake.seen` on the other side
(`app/src/doorbell.test.js`). A phone owes:

- The action is **in the shade** on a room's bubble, with its label and its
  check; the chat group's header has none, and neither does a shared, conflict
  or update bubble.
- **Tap it**: this phone's bubble comes down at once — and stays down (the next
  look, the next wake, must not put it back). The room's dot clears on the
  desktop's drawer and on every other device of the member's, which is
  `common::push::settle` ringing them to withdraw their own.
- The same tap with the app **killed**: the broadcast starts this process on
  its own, `goAsync` + the wake lock are what let the POST finish, and logcat
  reads `Bubble: read; marking the room.` then `Bubble: the room is read.`
  (`adb logcat -s Talebox`; `Bubble: the read went nowhere: …` is the other
  answer, and the next look is the truth either way).
- A tap on a bubble whose extras went missing (a stale shade entry from an
  older build) does **nothing at all** — no crash, no app.
- Reading on the desktop takes this phone's bubble down too, and reading on
  this phone stops the room's next message from re-buzzing as a new spell.
- A room whose row the box served an older view with no `node` shows **no
  action**, and that is honest: there is nothing the bubble could say it drew.

**Replying from a bubble (2026-10-09).** A room's bubble now carries a second,
first action — `Reply` (`@string/notice_reply`, `res/drawable/ic_reply.xml`),
a `RemoteInput` whose typed text `Bubbles.kt` hands to `wake::reply`. What a desk
asserts is the shape: the action only on a room's bubble, `FLAG_MUTABLE` on its
`PendingIntent`, the id on the intent, the dispatch, and the follow-up bubble on
a hard failure (`app/src/doorbell.test.js`, and the Rust outbox's own cells). A
phone owes:

- **Reply is the action the shade shows** on a room's bubble, `Mark as read`
  standing behind it; neither appears on the group's header or on a shared,
  conflict or update bubble.
- **Tap Reply and type**: the words land in the room as the member — visible on
  this phone and on the member's other devices — and **the room's bubble goes,
  and its shade spinner stops with it** (a reply finishes what its bubble
  started). Replying is reading, so the room's dot clears too.
- The same reply with the app **killed**: the broadcast starts the process on its
  own, and logcat reads `Bubble: reply; sending.` then
  `Bubble: the reply is on its way.` (`adb logcat -s Talebox`).
- **`FLAG_MUTABLE` is the thing this row is really for**: with the app killed,
  the words typed into the shade must survive into the room. If they do not — an
  empty message, or nothing at all — that is an Android 12+ `RemoteInput` on an
  immutable `PendingIntent`, and the fix is the flag the Kotlin already sets.
- **Reply with the phone in airplane mode**: `Bubble: the reply is on its way.`
  is still the answer (a durable queue is not a failure), and the message reaches
  the room by itself on the next `Online` — no app open needed, and nothing about
  it is on the box until then.
- A reply the device could not even queue (no family chosen, or an id that
  names no room) posts a **follow-up bubble** under
  `@string/notice_reply_failed` with Rust's own reason — the one silence this
  device must not keep.
- A **blank** reply (the input swiped away) does nothing at all: no message, no
  bubble, no crash.

**The spinner and the header (2026-10-09).** A reply bubble is the shade's
until the app updates or cancels it; the receiver cancels it once the
write has returned, and the group's header comes down with the room when that
room was the last one announced (the told-set is Rust's —
`wake::answer`'s `clear`). What a desk asserts is the shape
(`app/src/doorbell.test.js`, and `wake::answer`/`Notify::forget`'s own Rust
cells); a phone owes these exact taps:

- **Reply to a room, then watch the bubble**: the shade's spinner stops and the
  room's bubble goes — success or hard failure alike. If it says "sending"
  forever, the cancel did not run.
- **Reply to the last room up**: the group's header (`talebox-chats-summary`)
  comes down with the room's bubble, so nothing is left standing in the shade.
- **Reply and look at the desktop** (and at the member's other devices): the
  room's dot is gone — replying marked it read on the box too. If the other
  devices keep the dot, the `POST /seen` after the reply did not land.
- **Reply with the device unable to queue it at all** (no family chosen): the
  room's bubble still comes down, and the follow-up bubble under
  `@string/notice_reply_failed` posts with Rust's own reason.
- **Mark as read on the last room's bubble**: the room's bubble goes **and the
  group's header comes down too** — no header standing over no room. The same
  tap with the app killed reads `Bubble: the room is read.` in logcat.

**The sound's own card (2026-11-16).** The media card is not a notice — it is
`NowPlaying.kt`'s (`docs/notifications.md`, the scope note "The sound's own card
is not one of these"), one sound and one `NOTICE` id — and it now has **one**
card: the foreground claim raises the page's own words (`Playing.notification`,
via the service's `claim`) and never a title-only waiting one (`bare` is reached
only when nothing is held, and the service stops right after it), a pause
updates the standing card instead of stopping the service, and `onDestroy`
DETACHes a held card and REMOVEs only a cleared one. What a desk asserts is that
shape and the words' road — `app/src/doorbell.test.js`, and the page's own
`card_of` → `Player` → `probe_of` chain — so a phone owes:

- **Play a tagged track** (an mp3/flac with ID3 or Vorbis comments, from the
  gallery's viewer): **one** card appears, with the file's own title, its artist
  and its album, and it does not pop, shrink or re-lay-out on the way up.
- **Pause, then play again, a few times**: the card stays the same card — same
  id, same three lines, artist still there — and never blinks out and back.
  The old fault was `follow` stopping the service on every pause; if it flickers
  now, `serve` is being reached again (`Playing.serve`,
  `NowPlayingService.onStartCommand`).
- **Stop the sound** (the pill's stop, or let it play to its end): the card goes
  with it — `stopForeground(STOP_FOREGROUND_REMOVE)` under `held == false` is
  what proves the DETACH/REMOVE branch still reads the sound's state.
- **Press the shade's play** on a paused card: the card is **not** re-raised as
  a bare "Talebox" line — the words are the same before and after the tap — and
  the sound resumes. The same for a headset key and a lock-screen key.
- **Press the shade's ⏮/⏭** and a headset's ±10 s keys: the card's arrows are the
  bar's own presses (`docs/vidni.md` §7.3 — a session steps an item, a film steps
  its own ten seconds, a lone sound restarts and has no next), the clock moves,
  and no second card stands beside the first. A card that redraws here is `front`
  raising something other than `claim`'s card.
- **Android 14+ and the paused claim**: with the sound paused and the app
  backgrounded, the `mediaPlayback` foreground service **keeps its claim** while
  the process is not playing — no `ForegroundServiceDidNotStartInTimeException`,
  no notification-shade warning about the type, and the sound resumes from the
  shade after a few minutes in the background (a frozen process would not). This
  is the one thing this change spends deliberately: a held sound holds the
  process (`Playing.held`, `NowPlaying.kt`'s header).

**The wheel (owner, 2026-11-21).** Both entries below read in the past tense
because both are built and measured: the distance is the engine's own answer for
this display, and the motion is a critically damped chase. They sit here and not
under *Open* because the only thing still owed is a **verdict**, not a build —
one log line off the owner's own machine. That is the shape of everything in
this section: what a desk can assert is asserted inside each entry, and the last
line of each is a person's.

- **The wheel: one speed, everywhere (owner, 2026-11-21: *"scroll is way faster
  on Home than in any of the slepau (which is odd), can we match the speed of
  home on the rest of the slepau"*)** — the toplevel takes the wheel
  (`src-tauri/src/wheel.rs`) and carries its **shape** into the page
  (`src-tauri/src/wheel.js`), which moves the box under the pointer and never
  the document (unchanged: the document is the engine's own scroller). What
  changed is where the *distance* comes from. A pixels-per-notch constant in
  Rust is a number for one display, and it was wrong twice over: measured with
  a real wheel (`tests/wheel.rs`, `WHEEL_PROBE=1`) this engine moves its own
  document **168px a notch on Wayland and 112px under X11 on the same
  machine** — the old constant (167) overshot the X11 island by half, and a
  desktop whose compositor calls a notch *one* axis unit instead of fifteen
  would leave an island at 11px a notch against home's 168: the fifteen times
  the owner reported. A notched wheel arrives as a direction with **no deltas
  at all** (one event a notch, both backends — so the delta cannot carry the
  step), and a smooth (trackpad) event's axis unit is worth 11.1px on Wayland.
  So the page now **measures the engine**: the distance the engine moves its own
  document for a gesture, divided by the units (or notches) that same gesture
  handed over — same display, same engine, same gesture — remembered across
  launches, and seeded with the Wayland pair until the first measurement. That
  seed is the one number here that is not the engine's own answer for this
  display; it is still a measurement of this engine (2026-11-20) and not a guess
  at the platform, and only a page whose document scrolls can teach the real one
  — home, which is where the app opens. Proved
  with a real wheel: an island and home move 168px a notch, both directions, at
  three speeds (one notch, three, a five-notch flick), **0px apart on all six**;
  and by hand, on a page whose engine moves 240px a unit, an island moving
  240px for that unit (the owner's shape, simulated — this desk's wheel has no
  smooth shape at all). `WHEEL_PROBE=1` on X11 gives 112 and 112. **The
  verdict is still his mouse**: the log line now prints the raw event shape
  (`wheel: notch Down nx=+0 ny=+1 at (…, …)` or `wheel: smooth dx=+0.00
  dy=-1.00 at (…, …)`), which is what says whether his machine is a notch or a
  unit — and the island follows his own engine either way.
- **The wheel's *motion* — home glides (owner, 2026-11-21: *"the wheel is still
  not working as it should (scroll not working the same way as home, there's no
  inertia)"*)** — the distance was the engine's own; the *curve* was not.
  `wheel.js` assigned the whole step in one `scrollTop` write, and home's own
  document is animated by the engine. Measured **from the page, every frame,
  from a real wheel** (`tests/wheel.rs`, the profile leg — a nested X11 display
  with XTest wheel notches, so the owner's session was never touched; the
  Wayland numbers 168px/notch are the earlier field measurement): one notch of
  80px covers 0% / 33% / 64% / 86% / 96% / 100% of its distance in the six
  frames after the event — rest at **65–80ms**, half at **10–20ms**, 90% at
  **40–50ms** — and a burst of three or five notches merges into one
  near-constant-velocity run of **~190ms** for 240–400px: that longer carry is
  what reads as inertia. So the page now moves the box with a **critically
  damped chase** (`TAU` 13ms, growing as √(span in notches); settled when
  within 2% of the gesture's distance), which starts at zero velocity,
  decelerates, and — unlike an ease on a clock or `scrollTo({behavior:
  "smooth"})` — **retargets mid-flight**: the target moves, the velocity does
  not, so a second notch adds its distance instead of restarting the curve.
  Side by side, home / island, from the first movement (px, rest, 10/50/90%):
  1 notch **80/80, 64/80ms, 0/0, 9/13, 34/42**; 3 notches **240/240, 194/143ms,
  7/2, 71/45, 143/100**; flick of 5 **400/400, 196/224ms, 0/15, 54/85,
  134/163**; the same two directions. The island is within a frame of home on
  one notch and within ~50ms on a burst (a burst's own clock moves by ~60ms
  between runs — frame alignment). `prefers-reduced-motion: reduce` keeps the
  instant jump (tested: two changes, one write).
  **Distance of a smooth (touchpad) wheel**: this engine keeps `scrollTop` on
  whole pixels — `el.scrollTop = 0.35` reads back `0` — so the old
  `el.scrollTop = top + step` lost every fraction (40 × 0.35px landed on
  **0.00px of 14**). The page now carries its own float position per box and
  never re-reads the box to compute the next step: the same 40 events move
  **14.00px**, and 60 × 0.55px move **33.00 of 33**. The box's own motion
  cancels the glide (a key, a touch, a resize, a scroll somebody else made, an
  island swapped out), so it can never fight the engine. And the gesture now
  says its own number in the app's log (`bridge.js` copies the webview's
  console): `[wheel] gesture: 1 notch down, home 167.0px, island 167.0px
  (0.0)` — events, what home gets for them, what the island got, and the
  difference. **Still his mouse**: the Home-vs-island diff is two lines of log
  away, and the parts that are approximated are the *burst* (ours ~143–224ms
  against home's ~193ms) and the fact that home's own curve was captured on an
  X11/XTest display, not his Wayland session — same engine, same animation
  machinery, the distance scaled to 168px a notch.

## Verified fine (don't re-chase)

- Upload spool across kills; weeks-asleep token expiry (whoami →
  `SignedOut` → journal gates → login remints); rotation doesn't tear
  down the Rust window.
- `NODE_PATH`/`GUEST_PATH` twins pinned to `config/routes.toml` by
  `bridge.test.js`; capabilities stay `core:default`; version wiring
  tauri.conf → workspace; the release's cleartext ban (a network security config
  that permits 127.0.0.1 only) doesn't block an `http://` node (rustls is
  exempt).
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

  **What the desk proved** (2026-10-05): `app android --debug` builds the
  Android half against the NDK installed here, and the packaged manifest reads
  back with `aapt2 dump xmltree` as the design says — the `Doorbell` service
  under the connector's `PUSH_EVENT` filter, the permissions it needs
  (`INTERNET`, `POST_NOTIFICATIONS`, and the connector's merged `WAKE_LOCK`),
  both channel strings in the resources, and a `versionCode` from
  `app/Cargo.toml` through `app android`'s formula (`0.8.1` → `8001`), not
  gradle's fallback 1. Running it is the phone's half.

  **The device checklist.** Phase 9's device pass:

  - `adb install -r` the debug APK, then a distributor — the family's own ntfy,
    or any UP distributor: the picker, or the silence when none is installed,
    and `push.json` landing on the node carrying this phone's address.
  - Uninstall the distributor, open the app: the next enrolment sends
    `push: null` and the wakes stop.
  - A wake with the app **killed**. The connector binds our service for five
    seconds and holds a ten-second lock; the doorbell takes one of its own.
    Does the pass finish, or does this want WorkManager after all?
  - A chat turn with the app **killed** — the bubble the owner asked for, one
    per room, and a tap landing in it. Every durable tavla save pings
    `conversations` to the room's members
    (`conversation::manager::save_conversation` → `common::push::subscribe`), so
    a message does wake this phone, and the wake now carries tavla's wire
    (`core::ALONE_STREAMS`) and composes the room's sentence; what this APK
    cannot prove is the bubble itself.
  - The OS channel's bubble: **one per room**, each under the room's own id
    (`talebox-chat-<room>`), a later message in the same unread spell
    re-texting the same bubble without a second buzz, and the channel's name
    where a person meets it in Settings. Then read the room on the desktop and
    watch the phone's bubble come down (the read rings this device through
    `common::push::settle`) — the withdrawal a desk cannot show.
  - A click landing on the inbox — and on a **cold** start, where the tap is
    what launched the app and the webview may not be listening yet. The cold
    half is no longer a lost emit: `notify::open` stores the path beside a seq
    and `bridge.js` takes it once at load (`open_current`, the pair door's own
    shape), pinned by a cell in `notify.rs` and by `app/src/open.test.js`.
    What a phone still owes is that the tap and the screen agree — the queue
    is read from a desk, the page it lands on is not.
  - A download's **size** after the sheet saves it. Android reads a SAF
    document's size off the provider's own row, and a file a second process
    wrote and closed does not make the provider look again — so Files,
    Downloads, the gallery and Recents could read 0 while the bytes are
    right. `commands::download` now drops the file and asks `Media.kt` to
    rescan the document; what no desk can settle is whether the provider the
    sheet hands back already refreshes on close (in which case there was
    nothing to fix) and whether the scan is the road that moves it.
    `adb shell content query --uri content://media/external/file --projection
    _display_name,_size --where "_display_name='<the file>'"` reads the real
    size with the scan in place; the same save with the scan disabled (comment
    `commands::download`'s `rescan` out) reads 0 if the provider was not
    refreshing on close and the real size if it already was — which is the
    honest answer to whether there was anything to fix at all.
  - Battery over a week of family-normal traffic.
  - The Kotlin plugin moved 1.9.25 → 2.2.20 because every connector 3.x
    wants a kotlin-stdlib ≥ 2.0. That is the riskiest line in the feature — it
    affects the whole Android build, not just this. The desk's half is done
    (the APK above compiles), so *does it still run* is the phone's question
    and the first thing to watch. If it goes badly, the fallback is to drop the
    library and speak the UnifiedPush intents directly: the spec is small and
    our wake decrypts nothing.

  **What a wake says in logcat** (2026-10-05). The doorbell and the core now
  share one tag, so `adb logcat -s Talebox` reads a wake end to end:
  `Doorbell.kt`'s own lines and the `info!` lines `wake.rs` writes — which
  reach logcat only through `lib.rs`'s Android logger, no longer
  `env_logger`'s discarded stderr. Four wakes, four readings:

  ```
  # a ring that found nothing
  Doorbell: rung; in front=false; looking.
  Doorbell: a cold look, in front: false.
  Doorbell: 0 notice(s) to say.
  Doorbell: 2 bytes back, 0 to say, 0 posted.

  # a ring that found notices
  Doorbell: rung; in front=false; looking.
  Doorbell: a warm look, in front: false.
  Doorbell: 3 notice(s) to say.
  Doorbell: 412 bytes back, 3 to say, 3 posted.

  # a ring nobody answered (the node never came up inside wake::PATIENCE)
  Doorbell: a cold look, in front: false.
  Doorbell: nobody answered the door; the next open will catch up.
  Doorbell: 2 bytes back, 0 to say, 0 posted.

  # a ring while the app is in front (the hush)
  Doorbell: a warm look, in front: true.
  Doorbell: 0 notice(s) to say.
  Doorbell: 2 bytes back, 0 to say, 0 posted.
  ```

  A wake that lands on a `PushService` Android has already destroyed says
  `Doorbell: the service had gone; a fresh lane took the ring.` before its
  look; one that cannot even be queued says `Doorbell: the ring could not be
  queued: …`. A distributor that reconnects flushes the wakes it cached
  while the phone was away, so a burst arrives where one ring was meant —
  every wake still says only *look*, so the burst is answered by one look
  and one behind it, and the rings that took the second one are counted:
  `Doorbell: N ring(s) folded into one look.` (#419, 2026-10-09). A wake that
  fetched a tail also says what its faces did — `Doorbell: the roster names N
  face(s); M of K line(s) drew one.` (#420, 2026-10-09) — because an all-grey
  bubble is silent everywhere else. On the
  box, the journal now carries the pusher's own dial at `info`:
  `<endpoint> took a wake.`, `<endpoint> said <status> to a wake.`,
  or `Couldn't reach <endpoint>: …`.
