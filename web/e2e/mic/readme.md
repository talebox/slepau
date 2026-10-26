# The microphone walk

The play room's **microphone road** as a **listen loop**: press `● record`
once, and turns keep coming on their own — the `AUDIO` frames a person is
speaking go up the socket, the engine's detector closes each turn, and the page
opens the next one while the mic stays up. Walked in **headless Firefox**
against the stub. Nothing else in the tree can walk it: the pixels lane drives
chromium, which has no capture device at all, so the record button was only
ever *looked at*.

```sh
node web/e2e/mic/mic.mjs                                  # the dev lane at 127.0.0.1:8000
node web/e2e/mic/mic.mjs --page http://talebox.localhost:8000 --wait 20000
```

It needs a server answering `/play/audio` (the dev lane is `parcel watch`
behind nginx) and `/usr/bin/firefox`. It exits non-zero when one press does not
produce a second turn, and prints:

- **every uplink frame the stub heard**, in order — name, bytes, ms since the
  session opened, and the loudest sample in an `AUDIO` frame (so "the page sent
  nothing" and "the page sent silence" cannot be confused), then a summary:
  frames, bytes each, the live spacing before the loop's second `TURN`, and the
  rate those bytes really are;
- **the button's own labels**, in order (`● record` → `■ stop` → `● record`);
- **every turn card** the page itself drew, with the legs the loop rests on —
  `t_end_of_turn_at` (the detector's, so no `COMMIT` closed it),
  `t_first_partial`, `t_audio_first_recv`, and the answer.

`firefox.mjs` is the plumbing: a scratch profile (`user.js` fakes the capture
device and the permission, and lets an `AudioContext` start without a trusted
gesture), a spawn, and a **WebDriver BiDi** client — Firefox 157 has no CDP
door (`/json/version` answers 404; `remote.active-protocols` = 3 still answers
BiDi only), so the endpoint is the printed `ws://…:port` **plus `/session`**.

The rails are `../pixels/stage.mjs`, the same stub the pixels lane dials: it is
raised on an ephemeral port and the room is pointed at it through its own
`stage` field.

## What it holds

Measured 2026-10-17, three runs of the same walk: **one press, three turns**
(the loop keeps going as long as the mic is up), 84 `AUDIO` frames of 3840 B
(24000 Hz × 80 ms) at 24013 Hz measured against 24000 declared, each turn's
card showing `t_end_of_turn_at` as a number — the detector closed it, and no
`COMMIT` was sent at all. `■ stop` put the button back to `● record`, closed the
turn in progress, and nothing opened behind it (three cards at the stop, three
2.5 s later).

The walk asks for **two** turns, not three: a second one with the button
untouched is the fact; how many more follow is the loop working.

## Two limits it names

- **The stub cannot hear.** Its detector is a window of audio
  (`SESSION_TURN_MS` in `stage.mjs`), not the real box's window of silence: a
  headless browser's only capture device is a tone that never goes quiet, so a
  stub that waited for silence would never close a turn and the loop could
  never take its second one. The real engine's silence detector is what the
  page runs against in the owner's tab, and `.tmp/loop-probe.mjs` measures it
  on `tarak:4040`.
- **A tone is a voice to a client that cannot transcribe.** Firefox's fake
  device (peak 3277) reads as speech to any energy test, which is why the page
  has none any more: the barge-in gate it used to carry false-positived on a
  room and is off. It is also why the `no_speech` brake (a turn that heard
  nothing is reopened only once the person speaks again) cannot be staged here
  — the stub always hears its own scripted transcript.

## The bug this walk was built for (2026-10-17, history)

The old walk held `[data-play=talk]` down and reproduced a real bug: `HELLO`,
`TURN`, then `COMMIT` 10 ms later and **no `AUDIO` at all**, because the act row
re-lays-out the moment the turn opens and the button slid out from under the
held pointer. The page now takes a **press** (`pointerdown`) as the gesture, so
there is nothing to slide out from under; the gesture machinery that measured
that bug went with it.
