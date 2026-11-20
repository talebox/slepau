# vidni — the screen pose

> **Status: design round open, 2026-11-16.** Nothing is built. The owner's
> brief is below verbatim in intent, and §5 is the list this doc is judged by.
> `docs/readme.md` indexes it; the implementation ledger lives at the end and
> is updated as slices land.

**`vidni`** is Lojban for *screen, display*. It is the name of the mode, the
crate and the settings row — and in prose a phone is **a hand** and a TV is
**a screen**, two words this tree already uses (`web/apps/tavla/lib/press.js`
calls a touch "a hand on a message").

## 0. Why

The app runs on a phone, a tablet, a Google-Home-style tabletop, and a
television. Those are not the same device: a TV has no touch, no keyboard and
somebody sitting far away; a tabletop has a screen worth showing and a hand
worth using. Today the app draws the same shell on all of them, so a television
gets a member UI nobody can drive, and a tablet cannot be *the thing in the
room* the others send to.

So: a device can **be a screen**. A hand says "play this over there" — a record
from the library, a note from chunk, a video — and the screen shows it, alone,
for the room.

## 1. The device fact

Which device is a screen is a **device fact**, never a family fact: it
describes this box's hardware, replicates to nobody, and is not the family's
business (`docs/rilti.md` §4 ruled the same for a download).

- **Detected** on Android from the platform, the way `NowPlaying.kt` and
  `Notices.kt` already read it: `UiModeManager.getCurrentModeType()` —
  `UI_MODE_TYPE_TELEVISION`, `UI_MODE_TYPE_APPLIANCE` (the tabletop) — plus
  `hasSystemFeature(FEATURE_TOUCHSCREEN)`.
- **A tri-state setting**: `auto`, `screen`, `hand`. `auto` decides from the
  hardware; a television answers `screen`; a phone answers `hand`; a tabletop
  is offered both.
- **Offered only where it can be chosen**: the row appears where there is a
  touchscreen. On a device with no touch it is **forced on** and the row is a
  sentence, not a switch — a screen with nobody in front of it must not be able
  to become a phone by accident.
- Stored beside the app's other device state, read at boot, so the app **opens
  as what it is** — no first-run ceremony on a TV.

## 2. The pose (KISS)

A screen draws **one thing**, full-bleed, on black:

- **Nothing playing**: a big white gear on black, centred — the machine's own
  mark, no chrome, no furniture, nothing to tap that a room cannot tap.
- **A sound**: the cover, blurred, filling the back; the minimal transport in
  the middle — pause/play, skip back, skip forward. Nothing else.
- **A video**: the video, full-bleed, with the same transport appearing on a
  gesture and leaving on its own.
- **A note from chunk**: the note, drawn as a note (`docs/notes.md` — line 1
  is the title), on black, at reading size for a room.
- **A transition is a 2 s fade**, in and out, whatever is arriving or leaving.
- **A hand can drive it**: whichever hand sent the thing may pause it, skip it
  or take it back. A second hand asking for the screen **supersedes** the first,
  and the first is told.

## 3. The transport

Everything below already exists and must be reused, not reinvented:

- `common::push` addresses **one device** and wakes it with a payload — that is
  the "play this over there" road, with the verb as the payload.
- The roster the drawer already draws is the picker; a device's own id is in
  the app's core (`This device is <proquint>`, `app/src-tauri/src/core`).
- The screen's player is the shell's one sound (`web/common/stores/sound.js`)
  and its media session, so a screen gets the Android card on a tabletop exactly
  as a phone does.

## 4. What is not this

- Not a general casting protocol: one verb at a time, and the first is
  *a record plays on the screen it was sent to*.
- Not a second player: the screen draws the shell's player.
- Not a family fact about who owns the TV.

## 5. What "done" means (the owner's list, 2026-11-16)

The mode is finished when, on the pixel lane, all of these hold:

1. A device with no touch **opens as a screen**, with no way to become anything
   else; a tablet **offers both** and remembers the answer.
2. With nothing playing: a **big white gear on black**, and nothing else.
3. A **sound** sent from a hand plays, and the screen shows the **cover, blurred,
   on the back** with **pause/play, skip back and skip forward in the middle**.
4. A **chunk note** sent from a hand is shown, readable, on black.
5. A **video** sent from a hand plays full-bleed.
6. Every change of what is playing is a **2 s fade** — in and out.
7. The sending hand can pause, skip and take it back; a second hand supersedes
   the first, and the first is told.
8. **Nothing an element draws is fed bytes it cannot draw** — the crash of
   2026-11-16 was an `<img>` handed an mp4 through WebKitGTK's GStreamer
   backend, and a screen that plays whatever it is sent is the shape that made
   it fatal. Every incoming record is kind-checked before an element sees it.

## 6. Implementation ledger

| slice | what | state |
|---|---|---|
| 1 | the device fact, the tri-state setting, detection, forced-screen on a TV | |
| 2 | the screen pose: black, the gear, the fade | |
| 3 | one verb end to end: a hand sends a record, the screen plays it, the hand stops | |
| 4 | a chunk note and a video over the same verb | |

## 7. Unverified

- What a real television and a real tabletop report (`UiModeManager`'s answers
  on those devices) — the desk can only read the code path.
- Whether a TV's own remote reaches the app at all, and as what.
