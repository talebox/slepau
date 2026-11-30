# vidni — the screen pose

> **Status: design decided, 2026-11-16; slices 1–4 built 2026-11-19; §7 is the
> redesign the owner asked for on 2026-11-21, agreed the same day — slices A (the
> backbone: two rows and the echo), B (the session follows the hand), C (the
> two-channel stage: a bed, and a note, an image or a video over it) and D (the
> home: `pin`, `release`, a name that outlives the page, and authority that
> expires) are built, and §7.10's way out (the screen's own hold and its sheet —
> **only a device writes its own pose**, so a hand cannot pose it) is built; E is
> not.** §5 is the owner's done-list and has not
> moved a word; §1–§4 are the decisions, each with the alternative it rejected;
> §6 says how a screen is proved and carries the ledger.
> The built wire is **one row per screen** — `stage/{device}`, the room's state,
> written by **acts** — with `pose/{device}` beside it, the device's own word, on chunk
> (`slepau/chunk/src/db/cue.rs`, `web/common/stores/screens.js`, §2). What is
> still unverified is §8. The pixel lane's `vidni` walk proves the pose through
> `idle`, `sound`, `morph`, `remote`, `echo`, `fade`, `cut`, `note` and `video`, the hand's
> sentences through `superseded` and `refused`, slice B's session through
> `session`, `skip`, `paused`, `drift`, `named` and its follow-up's `attached`,
> `one-off`, `detach`, `reattach` and `take`, slice C's two
> channels through `present-cast`, `present-note`, `note-skip`, `dismiss`,
> `present-image`, `present-video` and `reel`, **slice D's home through `pin`,
> `name-survives-reload`, `home-after-cast` and `release`**, and the focused-window report's
> `background`, `background-pending` and `background-resume` (a hidden screen
> obeys within the bound, a request is drawn in flight beside the echo, and a
> focus re-read refreshes without replaying a command); `--flow vidni-web` proves
> a browser may choose to be a screen; and §7.10's way out through `pose-hold`
> and `pose-idle`, with `docs/readme.md` indexing this. **§7.12 —
> every media type's road to the screen, and the control a hand presses — is
> decided and built**, and proved through the surfaces a person uses
> (`picture-on`, `video-on`, `note-on`, `sound-on`, `page-on` and
> `sound-in-a-note`).

**`vidni`** is Lojban for *screen, display*. It is the name of the mode and the
settings row — and in prose a phone is **a hand** and a TV is **a screen**, two
words this tree already uses (`web/apps/tavla/lib/press.js` calls a touch "a
hand on a message").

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

Which device is a screen is a **device fact**, never a family fact: it describes
this box's hardware, replicates to nobody, and is not the family's business
(`docs/rilti.md` §4 ruled the same for a download).

**What is stored is the member's word, not the answer.** `<data>/device.json`,
`{"pose": "auto" | "screen" | "hand"}`, through the house write
(`client::family::store::write_atomic`) at a new leaf beside `device.key` — the
one leaf in that tree that is device-wide (`Store::device_key_path`,
`client/src/family/store.rs`; `app/src-tauri/src/core/paths.rs` repeats the
reason) and therefore **the only one readable before a family exists**, which is
what lets a television on a stranger's wall open as a television instead of as a
first-run screen. The resolved pose is **not** stored: a stored answer could never
change when the hardware does, and `auto` must be free to answer again next boot.

**What is detected is the hardware, once per boot, by the side that can see it.**
Kotlin owns one sentence — `UiModeManager.getCurrentModeType()`
(`UI_MODE_TYPE_TELEVISION`, `UI_MODE_TYPE_APPLIANCE`) and
`hasSystemFeature(FEATURE_TOUCHSCREEN)`, read the way `Scanner.kt` reads
`FEATURE_CAMERA_ANY` — answered as `{ui_mode, touch}`. **Rust owns the other** —
which pose this box was told to be — and the one pure `resolve(word, hardware)`
that turns the two into a pose, tested with no device in the room (`agent test
app`). `ShellState` (`app/src-tauri/src/commands.rs`) already carries the family,
the queue, this device's `Device::id()` and whether a scanner exists; it gains
the resolved pose, the word and `touch`, which `app/src/bridge.js` hands on
beside `app_info`, and one new command writes the word back. The page decides
nothing: it obeys.

`auto` resolves by (2026-11-16):

| hardware | `auto` answers | the settings row |
|---|---|---|
| no touchscreen | **screen**, always | a sentence, not a switch |
| a television (no touch anyway) | screen | a sentence |
| an appliance / tabletop, touch | screen | offered: screen · hand |
| every other touch device (phone, tablet, laptop) | hand | offered: screen · hand |

The row is the account page's device strip (`web/apps/auth/Account.svelte`),
beside the background-sound switch that already says *this device only*: a pose
is that kind of fact and deserves no home of its own.

**Why a no-touch device cannot become anything else.** A hand's whole UI is
hands — taps, a drawer, a keyboard for the search box — so a television set to
`hand` is a member UI nobody can drive, and the one device you cannot walk over
to fix. Where the hardware says there is no hand, the setting is a one-way door,
said in a sentence rather than offered as a switch.

**A browser is never *forced* to be a screen, but it may choose.**
`web/apps/talebox/device.js::device_kind` is honest about what a user-agent
string can say and a touchscreen is not in it, so a browser has no hardware
half: `screen` or `hand` is the person's word, offered on the account page's
same row and kept in `localStorage` (as `@stores/background` holds its
background-sound wish) — and, because a browser is a page, taken at the tab's
next load, since a page that is a screen has no settings row to come back
through. The app answers the file; a browser, only itself. The pixel lane also
runs the bundle in chromium, so the word is what a shot sets and the hardware
half is the unit test.

**Only the device writes its pose.** `pose/{device}` is the device's own word
about its own hardware: **a hand cannot change another device's pose** — the
controls that change one are on the device itself (`apps/auth/Account.svelte`'s
row at `:684`, `:690`, `:712`, `:718` and `apps/talebox/Vidni.svelte:306`, both
through `@stores/pose::turn`) — so the box refuses a write that names any other
author (`slepau/chunk/src/db/cue.rs`'s `Cues::pose_apply` and `socket.rs`'s
`Pose` arm), and the picker offers no such press (§7.10). A browser has no
`device.json`, so its row is the only box-side home its word has:
`@stores/pose::turn` writes it (`{word, at, by}`, authored by the device), and a
load replays it. A row from **before** that load is the word the load already
read — state, never news — which is what makes a kept `screen`
stick; a row written after it is the same device from another surface, and is
applied at the next load, like every pose.

**A television is a screen *and* an install** (2026-11-21). The pose above is
what the app does once it is running on a television; getting it there was a
separate gap, and the manifest closed it
(`app/src-tauri/gen/android/app/src/main/AndroidManifest.xml`). Android reads
`android.hardware.touchscreen` as **required unless the manifest says
otherwise**, so every leanback device filtered the app out before a line of it
ran — Play called the television unsupported and a sideloaded APK was installed
and invisible. What the manifest now says, one APK:

- `android.hardware.touchscreen` and `android.hardware.faketouch`, both
  `required="false"` — the pair a TV-compatible app declares; a phone still
  says it has one (`Vidni.kt`'s `FEATURE_TOUCHSCREEN` read decides the pose, not
  the install);
- `android.software.leanback` `required="false"` — a shape we *can* wear, not
  the only one: `true` would hide the app from every phone in the house;
- a second `MAIN` filter on `MainActivity` carrying
  `android.intent.category.LEANBACK_LAUNCHER`, beside the phone's `LAUNCHER`
  one — a leanback launcher lists only activities that say this, which is why
  the TV home row showed nothing at all;

and one picture: `android:banner`, 320×180 at `drawable-xhdpi` (160×90dp), the
size the TV home row draws, rendered from the same mark as the launcher icon by
`optics render` (`scripts/optics.nu`'s `tv_banner`) and gitignored like every
other raster — a committed banner is a decision nobody can re-run.

**What a remote can reach is a design rule, and it is the room's, not the
WebView's.** A television has no pointer, so the keys a remote has are the
stage's own: `Vidni.svelte`'s `remote_key` reads **one table**
(`vidni.js::remote_act`) — `←`/`→` are the timeline (§7.3, 2026-11-25), **OK is
the transport's play/pause**, and `↑`/`↓` are **nothing**. The owner, 2026-11-30:
*"can we make the center button play/pause and top/bottom buttons not do
anything for now (or is it an inherent android tv behaviour we can't change?)"*
— **it is not inherent.** Android's WebView answers a D-pad it is not told about
with the browser's default: centre raises a click on whatever has the focus, and
`↑`/`↓` walk it. That *was* the room — every control was focusable, the
transport's buttons were tab stops, and the vertical axis walked them — so the
repair is the page's and the shell's: the controls are **no tab stops any more**
(`tabindex="-1"`, `VidniTransport.svelte`), the focus ring is gone with the walk
it was drawn for, and `MainActivity.dispatchKeyEvent` consumes OK/enter, media
play-pause and the vertical pair **before the WebView sees them**, replaying the
key as the page's own `keydown`/`keyup` (`Remote.key` → `commands::key` →
`bridge.js`'s `talebox://key`). **One press, one answer**: the consumed Android
event is the double-fire guard, and the page's one handler is the only thing that
says what a key means. A **held** OK is still §7.10's way out — the hold speaks
first, and a *short* press is the toggle, read at `keyup`.

**The ring's dial is still a keyboard's slider** (`@comps/Waveform`'s
`role="slider"`, drawn for a hand's page), but no D-pad can land on it and the
room's CSS removes its ring. The shell's own entry screen (`app/src/shell.css`)
keeps its ring: that page is a form, not the room.

**What this costs.** The pixel lane's checkpoint is `remote` now (§6): it proved
focusable controls, rings, a ↓/↑ walk and Enter's click, and it proves the
reverse — no tab stop, no ring, a vertical pair that moves nothing, and a centre
that is the transport's.

**A video is the one thing whose strip is not always on** (2026-11-21): while it
plays its transport is away (§7.3), and *away* means not drawn, not pressed and
not read — `tabindex="-1"` (which the whole strip's controls carry now), `inert`
and `aria-hidden` — because a control a tap can still find in a strip nobody can
see is the worst of both. An arrow brings the strip back (and, on a video, seeks
±10 s — §7.3); a paused picture keeps it up. `stage.js::transport_shown` is the
rule, `Vidni.svelte` the timer.

## 2. The transport: the room's state on chunk

**`common::push` stays exactly as it is: a wake carries nothing** — "there is no
body parameter anywhere in this file" (`common/src/push.rs`'s header, promise 16,
`docs/notifications.md`), which is why a woken device re-reads its own views
rather than being handed someone's words. An earlier draft of this doc said
push *addresses one device and wakes it with a payload* — **wrong in this tree**,
and this section is the correction: a wake resolves to a **user's** endpoints
(`Audience::Users` over `Registration`), never a device, and delivers nothing.
Device addressing would be a fourth `Audience` and a device on every registration;
the screen does not need it, because **while a screen shows it holds the family's
socket**, and a socket ping is the same body-less "something moved". A screen
whose app is dark is out of scope (§8).

**What runs today is the wire of §7.1: one row per screen, and that row is the
room's state** — `slepau/chunk/src/db/cue.rs`, `web/common/stores/screens.js`.
Two earlier shapes are gone: the one-row cue this section first described (a
screen's `here` heartbeat and a hand's intent on the same last-writer-wins row,
so every fifteen seconds the heartbeat overwrote "play X"), and the two-row verb
wire that briefly replaced it (a `cue/{device}` row of verbs, which meant a
redelivered verb could skip a song nobody pressed). §7 is the design of record;
this section says what crosses the wire.

| resource | written by | shape | law |
|---|---|---|---|
| `stage/{device}` | **anyone in the family**: a hand's **act**, or the device's own beat — **the box stamps `at`** when it accepts; the device is the one writer of the sample anchors (`bed.sampled_at`, `show.sampled_at`) and of its own `error` | `{at, by, age_ms?, name?, idle, bed, show, error?}` | **per group** — `bed`, `show`, `idle`, `name`, and the device's own `error` — each **patched** (a field it does not name stands, `null` clears one), each stamped with the **box's** clock when it lands, in arrival order (§7.2) |
| `pose/{device}` | **the device itself** — no hand may write it | `{word, at, by}` | LWW by `(at, by)` on the device's own clock; **the one home of the pose** — the device's word on the box, and the stage row has no field for it (§7.10). A write naming any other author is refused |

Both ride chunk's resource table — the one service every hand and every screen
already holds a socket to (`Chunk::Stages = stage`, `Chunk::Stage =
stage/{device}`, `Chunk::Pose = pose/{device}`). **Neither row is a record**: no
graph, no journal, no replication — the live maps are `db/cue.rs::Cues` and
are deliberately absent from `DBData`, so a box that restarted owes nobody a
replay (a screen re-echoes its row on boot and a hand re-casts). **Two fields
are the exception**: a screen's `name` and `idle` are words about the *device*,
not the present tense of a room, so they are durable facts — chunk's `devices`
table, written through in the act's own transaction and carried in `DBData`
(`docs/persistence.md`, "The room's durable facts"). The row stays live — a
fact does not make a screen that is up — and a device comes back from a
restart named, showing the idle it was pinned to, the moment it echoes.

- **`stage` is the room.** Its groups are §7.1's shape and nothing else: `idle`
  (what the screen shows at rest — the gear, a list, or a record, §7.5), `bed`
  (what is playing through it), `show` (what is up over the bed: a record or a
  reel, or `null`), `name` (a hand's word for the screen, §7.4), and the device's
  own `error`. **The bed's `position`, `duration` and `playing` are
  the element's real clock**, and the device is their one writer: the beat every
  **15 s** (`STAGE_BEAT_MS`) says where the element was at **`sampled_at`** — the
  device's own clock, the only second a bar extrapolates from. The group's `at`
  is the box's stamp of the act that last named it, and the row's `age_ms` its
  age as served.
- **The wire carries samples for liveness, the page carries the clock.** A bar
  between beats is `session.js::bar_at`'s arithmetic, repainted by the hand's own
  one-second tick (`@stores/screens::claim`) with no frame sent, so a throttled
  timer costs a hand a stale *sample*, never a stale second.
- **A write is an act, not a verb**: `{at, by, …only the groups it changes}`.
  `skip` is a bed naming its index, `pause` a bed naming `playing: false`,
  `present` a `show`, `dismiss` a `show: null`, `load` the bed alone (what is on
  top stays up over it) — and a row naming no group is refused, because there is
  no verb list left to fall back on. §7.2 is the merge rule (each group
  **patched**, each stamped with the box's own clock, arrival the order, `null`
  clearing a field) and the reason the verbs could go.
- **A list is a reference, never a copy.** The bed names its album's or
  playlist's **key** (`{kind, source}`) and a `show` or an `idle` names a reel's;
  the items and their display words stay with the service that owns them
  (kurji's album key, rilti's playlist key). The box holds no catalogue, so it
  cannot say what track 3 is — and no bar is ever drawn from a copy it kept.
- **The picker is the fresh rows** (`STAGE_FRESH_MS` = 45 s of **age** — the
  box's `age_ms` plus the time a page has held the row, never a difference of
  clocks) **and nothing else**: there is no other device directory here. **A
  `pose` row is not a screen saying it is up.**
- **The device's own word, and the pose's one home**: `pose/{device}` =
  `{word, at, by}`, written by the device and by nobody else (§1, §7.10). The
  device's own surfaces read it to keep the word in step; a hand cannot change
  **another** device's pose, and the stage row carries no pose — there is no
  second, writable copy.
- **`error` is the device's own word** (§7.6): a closed set (`media`, `unknown`,
  or `""` for nothing), written by the device on the row a hand is already
  drawing. A device that cannot draw what it is told does not apply it and says
  why.

**Who may send**: any member of the family — a row is family state, and its `by`
says who wrote the last act. **Who may write *what* is the client's rule**: the
box records each group's author and merges what it is told, so a device's beat
names the bed it is playing and nothing else. **How a hand is refused**: it is
not, by a word.
The device is the one that refuses, and it refuses by *not applying* the act and
putting the reason in `error` on its own row. There is no `refused` verb, no
`request_of`, and no `obeyed` any more: a screen answering a hand was a word in
the hand's own row, and the row is now the room.

**What the sending hand sees**: the row it wrote — the picker's line is read off
the row, not off an ack — and, because a device's beat keeps it fresh, the
screen's own clock: a live strip on the hand's cast panel with the name (when a
hand has given one, §7.4) or the device id, the bed's place and the record's
title, `m:ss / m:ss`, and playing or paused (§7.7's `echo`). When a **second
hand** writes the same row, the first reads `by` and `at` move off its own act
and is told in the place it asked: "Another hand took the screen." Not a
notification — `docs/notifications.md` is the machine talking to a pocket, and
this is a hand's own act being answered.

**Every transport action follows the cast** (§7.2, B). Once a bed stands the hand
writes **acts**, never a local move: play (resume), pause, skip (the list's next
item), seek (a position in seconds) and stop; the screen obeys and echoes, and
the hand's own bar becomes the screen's bar — the item, the place and the row's
**own** clock, not its paused element's. **Casting moves the sound, and the hand
is a remote while it is attached**: the hand's element pauses on a cast, and
starting something else in rilti while attached is another cast — not a local
play, because there is one player, not two. **There is no mirror** (the owner's
correction, 2026-11-21): an **explicit detach** hands the bar back to the hand's
own sound while the screen plays on — the cast card (§7.13), opened from the
sound slot, is where `Attach` is — and **take it with me** adopts the bed at the
row's position and sends the screen back to its idle. The relationship is the
hand's own state, never a wire field (`attached$`, one store value,
page-session: a reload loses it and a hand re-attaches with one press). A sound
that is **not a list's item** — a chunk voice note, a chat clip, a sound from any
other island — plays in the hand and leaves the bed alone: a different medium,
not a change of what the room is watching.

**Drift correction is built** (B): the hand is authoritative for *what* and the
device for *where*. Each beat is compared with the hand's expectation at the
row's own `at`, and past **~1.5 s** — and never more than once per **5 s**, so a
buffering screen cannot cause a storm — the hand writes exactly one bed act with
the position it believes the screen should be at. A screen that plays a list's
track out moves on to the next item itself; an album is not a ring, so its last
track stops there.

**Every change is a notice; nothing is ever executed twice.** Nothing polls
either row. A write to `stage/{device}` **sends the row it is about** — a page
applies it where it lands, and the writer's own socket skips it because its
reply carried the same row (`common/src/socket.rs`) — so a read is only for a
page that missed the push. The **roster** (`stage`, the picker's list) **sends
the list**, built once from the read's own rows, when **the row a picker draws
moved** (`db/cue.rs::StageWrite::listed`) — a device appearing, its `name`,
`idle`, `playing`, what it plays, its `show` — and never for a write that only
re-stamped a group. **Unlike the row's notice it reaches its writer**
(`SocketCtx::broadcast`): a reply carries one row, a picker draws the list, and
a hand's own press is exactly when its picker must move. **The clock is one of
those facts**: a picker draws its second from `position`/`sampled_at`, so a beat
re-sends the roster too — and that notice is also what keeps a screen listed,
since a hand ages each row by its served `age_ms` against `STAGE_FRESH_MS` and a
playing screen nobody re-said would drop out of the hand's list mid-song (the
owner's vanishing door, 2026-11-27). A hand's **seek** re-sends it for the same
reason: an intent names a second the picker draws, so the page keeps **no second
spelling** of "the roster changed" (`apps/chunk/store.js`) — every notice is
applied where it lands, and no read is asked for it. A `pose/{device}` write
notices that row and never the roster.
Both are `ChunkDB::quiet_resources` — a room's rows never turn the machine's
gear — and a reader applies the row a notice names, or re-reads the row a bare
ping names. **A read starts from what the page already holds**: the roster's
notice carries every row, so a claim's row (`hand.js::open_claim`) and a
picker's hold (`hand.js::watch_holders`) subscribe with that row and ask only
for a device the roster has not named (`request_on: "undefined"`); a press on
a screen the list drew costs no row read and draws its bar at the speed of the
press. **A press that casts asks nothing at all** — its reply carries the row
and its write's re-list the roster, and that notice reaches its author — while
a **pick with no cast** sends nothing and is the one press that asks the list
(`screen_door.js::take`'s `cast`). **A burst of notices is one ask**
(`common/stores/socket.ts::maybe_request_update`): a re-ask is due once per
`REQUEST_COALESCE_MS` window and never while a request for that resource is in
flight — the reply is the answer the notice would ask for, and a notice that
lands behind it is one trailing ask on the window's edge. The retry path (a
reply that never comes) is `request_sub`'s, and a mount, a reconnect or a
remount asks at once: a first paint never waits out a burst. A change is written
at once, so the beat is only the row's **liveness**. **A redelivered act changes
nothing** (§7.2): the same `at` and the same words are the same row, so a resubscribed
read, a reconnecting socket and the app's focused-window edge (`wake() →
refresh()`) are updates to *state*, never a second act — which is why the
`skip` that skipped again on focus (the owner's report, 2026-11-21) cannot come
back: there is no verb to replay.

**The bar draws the row and, beside it, the request in flight** (`pending`).
Until a row reflects the cast, skip or pause a hand wrote, the bar keeps the
*screen's* item — the old one, still authoritative — and says `sending …`. A
row **older** than the act that does not reflect it is dropped as evidence; a
row **newer** than it that ignores it ends the request (the device, or another
hand, answered). The hand's own queue is never the bar while attached: its
selection is a request, and a person who taps track 7 sees the screen's track 3
with `sending track 7…` beside it, not a stale local queue.

**One bar, three surfaces.** rilti's bar, home's pill, the launcher's pill and
the serration's ear all read one derivation, `@stores/bar::bar$`: **attached,
the row** — its item, place, clock and `playing` — and **detached, `$sound`**,
exactly as before. The bug that made it one derivation (the owner, 2026-11-21:
*the older song is shown for anything that only shows the store values*) is that
a hand's own element keeps the last song it played locally for the whole cast
(`begin_at` writes a cast and touches nothing in the palm), so a surface reading
`$sound` named the older song while the room was on another. The pill's transport
goes where the bar's truth is: attached, its play/pause and seek are **acts at
the screen** (the rilti bar's `remote_act` pattern), never the palm's element;
detached, they are the element's, as they always were.

**A record's own player is the bar's too, and it was the one that lagged**
(2026-11-29). The family player (`@comps/Player`, drawn as a strip on a chat, a
note, a tile and kurji's grid, and as the dial on the viewer's stage) read
`$sound` directly, so while a screen stood it drew the **paused palm**: an attach
pauses the hand's element (§7.2 — the hand is a remote while it is attached), so
the strip froze on the last local second and the dial said *paused* under a room
that was playing. The owner's two reports — *"the same smoothness isn't true of
the normal bar for music with peaks (not the circle)"* and *"when attached
kurji's inspector for music doesn't follow the position of the screen"* — are one
disease: the hand's player and the room's player were two states. The player now
reads the same fold (`@stores/bar::strip_of_bar`): while the bar names its
record, that record's clock and `playing` are its face's, drawn by the same
drawing clock (`@utils/ink`, so the strip advances between the claim's one-second
repaints). The clock itself is `cue.js::row_at` — a row's age turned into a page
instant (`seen_at`), the same arithmetic the room's own list draws, and the one
`@stores/screens::claim` publishes the bar's `position` with — never the device's
`sampled_at` against this page's clock (§6). Detached — or while the bar names
another record — the element is the bar's, as before.

**…and the bar is a hand's only while it is attached to that exact screen**
(2026-11-29, the same evening). `remote$` is written by the claim, so a page
standing beside a screen playing the record has no echo — `strip_of_bar($bar)`
is `null` there — and kurji's inspector, opened on another page, still drew its
paused palm: the owner's *still not tracking*. A record's own player therefore asks
the **roster** too (`@stores/bar::playing_on`, off
`@stores/hand::screens$`): a screen whose `stage` row names this record and has
a transport is **followed** — its clock (`cue.js::channel_of`: a film's own,
the bed's under a still, and a picture alone follows nothing), its `playing`,
and the screen's own name said on the face (`data-follow-said`). A row's clock
is `cue.js::row_at` again, on the page's one-second tick. **A record sounding in
this hand is still the hand's**: a palm that is playing the record is not
taken over by a screen's row, and with no screen playing it the element is the
bar's, exactly as before. **While following, a press is inert** — it is the
screen's record, and starting the palm's element under it would be a second
sound (acting at that screen is `@stores/screens::cast(device, …)`, which this
build does not wire to a common face). **Its presses follow the same fold**
where the face *is* the bar's record or the hand is attached: they go through
the three acts `@stores/screens` already spells
(`bar_toggle`/`bar_seek`), published as `@stores/bar::bar_acts` at boot so a
*common* component never imports the room's socket (`@stores/bar` may not import
`@stores/screens` — a login page draws the serration). The roster is read under
the same rule and only where a room is loaded (`bar_acts` is `null` until
`@stores/screens` boots), so a player on a page with no room subscribes to
nothing.

**Which record in it, and what to call it, is its own one fold**
(`@stores/bar::on_bar_of`). The bar names the record the row names —
never the queue's index, which is the same rule as *the queue is not the bar
while attached* — and a page marks its rows by that same id
(`@stores/bar::mark_of`, the same fold gated on a transport), so a marked row
and the bar cannot say two things. The name is the **hand's own tags for the
record** when its queue holds the id (one lookup by id, never by title: the box
and the shelf are two catalogues), and the box's word — a stored **file name** —
only for a record the page cannot name; a playlist's record is never named with
the list's name and author. A reading with no transport (a still, a note) names
a record no row can be, so the mark is gated on `strip.transport`, never on a
row being truthy.

**The ring is the other question, and it is the session's.** A *record*'s row
marks the record (`mark_of`); a *container* — a list's row, an album's card, an
artist's card, a lead pick, a `Lately` row — wears the ring of the list the bar
is on, and that is `@stores/bar::lit_key_of`, the second fold: **the reading's
own `session`** (`kind:key`, its key half, the spelling a queue already carries)
while a screen stands, and **this hand's queue's key only while none does**. The
bug (the owner, 2026-12-01: *"also playing from a playlist on a screen seems
completely out of sync … also the playlist play icon doesn't feel to update with
the screen when attached … as if they were two different states"*) is that the
containers compared `$queue$` while the rows compared the bar: `begin_at` sends
a `load` and deliberately touches nothing in the palm, so this hand's queue is
stale for the whole of a cast — never the ring while attached. An **artist**
has no key in the echo, so `@stores/bar::artist_lit` resolves the card on the
page's own shelf: the lit album's `artist` tag (`browse.js::album_of`), and a
playlist — whose `artist` is its author — lights no artist at all. **A picture
or a film lights nothing**: a still has no container and a film's bed is paused
under it, the same rule that suppresses its `2 of 9`.

A note and a video arrive on **this same row**: `show` carries a record, and what
the record *is* is the record's kind (§4), never a verb of its own.


## 3. The pose

**It is the shell's pose, not an island.** An island would bring the machine's
chrome (serration, corner gear, drawer, pills), a route, a bundle and a
mount/destroy cycle for a screen that never navigates — and it would put the pose
under the one lifecycle rule a screen must not have: an island's destroy takes
the sound's element with it, which is the whole reason `@stores/sound` lives in
the shell root. So `Shell.svelte` draws the screen, `shell.js` mounts no island
and no history seam while the pose is a screen (a screen has no URLs to move),
and `body[data-vidni]` — written the way `Shell.svelte` already writes
`data-dive` — carries the pose into `shell.scss`: the page pinned to the house's
darkroom (`web/common/optics/styles/water.css`'s `.darkroom`: a room that keeps its
lights down in *both* themes) with every piece of furniture gone. `#chrome` holds
the screen; the drawer, the pills, the search and the serration are not rendered
at all; `#island` is never mounted.

**Nothing playing: the machine's own gear, screen-sized, white on black — an
outline, never a filled disc** (the owner, 2026-11-21: *"it's supposed to be an
outline not a filled white gear btw"*). The
drawing exists and is not a logo file: it is the solver's gear path,
`gear(n, phase, c)` in `web/common/utils/gears/core.js` — the node
`Machine.svelte` parks at the corner and `Gears.svelte` meshes on home. No
`web/common/optics/icons/*.svg` and no `LyraMark.svelte` (tavla's lyre) is a
gear; the machine's mark *is* the solved gear, and a second one drawn by hand
would be the second spelling of the one thing the shell is. It is a **stroke on
that silhouette** — `fill: none`, `stroke: currentColor`, `stroke-width: 0.3` of
the path's own units, so it is the drawing's own weight and not a constant in
screen pixels: **~8 px on the 1600×1000 room's 560 px gear** and ~3 px on the
phone's 218 px one. A hair under 1% of the room's height, which is ~5 mm on a
55-inch set read from three metres — the number the lane reports, not a guess.
It is drawn in the room's ink (`--text-main` under `.darkroom`: near-white on
near-black) and it **turns**, on the machine's own clock (`--phi`, transform-only;
`Gears.svelte` and `gears/Rack.svelte` say why nothing in `gears/` may own a
timeline) — because a still white shape left on a television for hours is a
burn-in. `prefers-reduced-motion` stands it still, and that still gear is a lane
shot.

**A sound: the cover, blurred and half down, on the back; the ring player in the
middle.** The
cover is the record's own picture rung — `poster_at(record, POSTER_Q)`
(`web/common/utils/media.js`: `type=image/webp&max=500_2`) — and that is what
makes the blur cheap: 500 px of picture, `object-fit: cover`, `filter:
blur(48px)` and a `scale(1.12)` so the gradient never shows an edge. **The blur
and the fade are never on one element**: a filter inside an animating layer is
re-evaluated every frame, which this tree already paid to learn
(`web/common/comps/gears/Rim.svelte`: *never an SVG filter — a filter in there
re-evaluates every single frame*). So the backdrop is a still layer, filtered
once; the 2 s fade is the opacity of the layer above it. No dependency and no
`backdrop-filter`. **The cover wears a 50% black scrim** while it is the bed's
own face (the owner: *"still album cover is blurred back but with a slight
darker tint say 50%"*): a flat layer at `opacity: 0.5`, so the pixels behind it
are halved — the lane measures the same patch of cover with the scrim off and on
and asserts the ratio — and not a `brightness()` filter, which would darken the
room's white ink with the picture and would have to be re-evaluated every frame
while it faded. A note or a picture over the cover keeps **its own** scrim at
**0.58** (§7.3): the two are one element at two levels, never one scrim doing
two jobs.

**The transport is the ring** — `@comps/Waveform`'s `pose="ring"`, the same dial
the viewer's player wears, at the room's own size (the gear's box, so the two
cross-fade in place) with the room's three controls in its hollow: play/pause on
the centre, the two skips just outside the rim, where the house has always put
them. They are `@stores/sound`'s `toggle()`, and the two room-sized steps
(`sound.js`'s `back`/`forward`, ±10 s) — a *screen's* own page presses its
element, so a hand's cast and the television cannot be two players. Three
controls and nothing else:
no timeline, no clock, no download chip, no name. **`Player.svelte` is not
mounted**, and that is a decision: it is the house chrome for a *viewer in a
page* — its ring box is capped at `21rem` (a phone-shaped card, far too small at
three metres), its hollow carries one bare glyph and a clock rather than the two
skips, and it adopts and measures the element for a strip. The screen reuses the
drawing (`@comps/Waveform`), the numbers (`@stores/peaks`, one ask per record)
and the same three calls — one player, two spellings, and no second dial drawn
by hand.

**The gear and the ring are one shape, cross-faded in place** (2026-11-21, the
owner: *"couldn't we just smoothly transition the rotating white gear … to the
audio player in circle mode? and transition smoothly back when stopped
playing"*). They share the room's centre and one diameter (`--room-dial`:
`min(56vmin, 42rem)`), so the dial's band lands where the gear's teeth were (its
outer edge is the gear's radius; where *inside* that band the wave sits is the
sound's own level, so a quiet track draws a smaller ring), the
bed's layer fades in to `opacity: 1` **over the floor** on the house's **2 s**
(**0** under `prefers-reduced-motion`, §7.3's law and not a second duration) — so
at any moment in between the gear is still under it, and the room is a cross-fade
in place rather than a cut — the gear does not turn as it goes, and the ring does
not turn either: the dial's angle **is** the seek position (its played arc and
head are the progress), and a rotating dial would move the playhead. When the bed
stops — a `stop`, the album's end, a `dismiss` that empties it — the same 2 s runs
the other way, the bed's layer fading out to reveal the floor it was drawn on.

**The gear is the floor's empty value, not furniture.** It used to be mounted
only while it was the room's face (2026-11-27, the owner: *shouldn't the screen
hide the gear so its not eating DOM and rendering when it doesn't have to?*),
and that question still stands where it matters: since §7.5 the gear is the
idle channel's *empty* value and the **stage** draws it inside the floor layer
(`VidniStage.svelte:71`), so the floor is always painted (a pin has the standing
of a cast) — and what stays conditional is the gear's **own clock**: `up` is
`vidni.js::top_of`'s answer, so a gear behind a cover does not run its `--phi`
clock for a room nobody is looking at, and its ink fades on the house's one
duration with every other layer. Its clock starts from the first tooth on every
return, which cannot be seen: seventeen identical teeth are symmetric at any
phase.

**A note: drawn as a note.** The note's view over the socket (`chunks/{id}`)
hands `props.title` and `body` — never a text to parse (`docs/notes.md`) — so the
screen draws line 1 as the title and the body under it, at reading size for a
room, and **not the props block**: that is the note's tail, not its prose. A
picture or a sound inside the body is dressed by the same rule as everything else
(`@utils/media_html`, §4).

**A video: full-bleed, with the same three controls**, appearing on a gesture and
leaving on their own: the shell's one `<video>` adopted by the screen's stage,
wearing the record's own poster (`VIDEO_POSTER_Q`, `ss=1`) until its first frame
lands. Its transport is a strip along the bottom, away while it plays (§7.3).

**A picture: full-bleed, at the rung of the box it paints in.** The presented
`<img>` fills the room (`1600x1000` in a `1600x1000` room) and its bytes are
asked at `PICTURE_STAGE_Q` — `type=image/webp&max=2000_2`
(`web/common/utils/media.js`, beside the two stage constants). That is not the
cover's rung and not a tile's: `POSTER_Q`'s `500_2` is a **cell's** key
(`max=N_2` is an *area* bound, so 500² is 250 000 pixels) and a television
stretches it ~3× across a room, which reads soft — the owner's report of
2026-11-25, and it was true: `screens.js::truth_of` handed a presented record
the facts door's own poster key, whatever the screen. The 2000 rung is
4 000 000 px², warm for a raster by the record's own policy
(`slepau/kurji/src/db/mod.rs`'s `INITIAL_VERSIONS`, image: 125/500/1000/2000),
and the ladder's top rung (4000) is the zoom's, not a room's. **The blurred cover
behind the bed keeps its 500** — it is blurred by decree, and 500 px of picture
under `blur(48px)` is the whole reason the backdrop is cheap.

**The fade is 2 s, in and out, and it is two layers over one stage.** One "what
is playing" is **one layer**: one element owning that thing's whole drawing
(backdrop and transport for a sound; the note; a video's picture). The stage holds
at most two — the arriving layer mounts at `opacity: 0`, the leaving one goes to
`0`, one `transition: opacity 2s ease-in-out`; nothing re-mounts at the end, and
the leaving layer dies on `transitionend`. `prefers-reduced-motion` cuts the
duration to 0. **A video's picture cannot be a layer** — one element in the app,
and a cross-fade would need two — so a video's layer is its poster, fading over
the shared element as the new body's first frame lands: the one bend, and it
bends because the one-sound rule is older.

## 4. Kinds: what an element may be handed

The crash of 2026-11-16 was an `<img>` handed an mp4 (`68fd0936`; tavla's
`chat_media`, `web/apps/tavla/lib/markdown.js`): WebKitGTK hands bytes it cannot
decode to GStreamer, a full VA-API h264 pipeline starts inside the image loader,
and the desktop app died at ~900 MB/s and three cores. A screen that draws
whatever it is sent is that shape with the volume up. So:

- **`kind_of` (`web/common/utils/media.js`) is the one function.** It reads the
  record's own probe row first (`probe_of(media)?.kind`, kurji's
  `slepau/kurji/src/db/probe.rs::SourceKind` and its `probe_word`) and only then
  the mime, answering `raster · raw · vector · video · audio · document ·
  unknown`.
- **The cue's `kind` is a hint, never the truth.** A cue that disagrees with the
  probe draws nothing and says why: a sender's word is not the bytes'.
- **The drawer is chosen from that answer, and each drawer builds its own URL for
  its own kind.** An `<img>` only ever gets a picture rung (`poster_at`,
  `picture_ask`); the `<video>` only a record the probe calls video or audio; a
  sound only through `@stores/sound`. `raw` takes the picture rung (the planner
  renders it, `docs/kurji_planner.md`), and `unknown` draws the record's id and
  one sentence and **no element at all**.
- Where a body has no record behind it (a bare URL, a `blob:`), the name check the
  tree already has is the fallback (`NOT_A_PICTURE`, `dress_of`) — a fallback, not
  a second spelling: the slice makes `kind_of` the rule and the others call it.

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

## 6. The pixel proof, and the ledger

> **The ledger's age.** From *"Slice B's checkpoints"* on, each block below is
> the record of a walk as it ran on its own date, against the wire of that date.
> The fields and modules it names are **that era's**: the echo's `present` and
> `home`, the `cue/{device}` row, `screens.js::truth_of` / `end_show` /
> `watch_note`, and `Cast.svelte`. Since §7 the presentation is the row's `show`
> (§7.3), the home is its `idle` (§7.5), a write goes to `stage/{device}` (§7.1,
> `web/common/stores/resources/chunk.ts:31`), `screens.js` is only the façade over
> `hand.js` / `screen.js` / `lists.js`, and the card is `ScreensPanel.svelte`'s
> with `ScreenRow.svelte`'s row. Read a checkpoint for what it proved, not for a
> field's name.

A screen is proved by a new flow on the pixel lane (`web/e2e/pixels/`, a
`vidni.mjs` beside `audio.mjs`): `node web/e2e/pixels/shoot.mjs --flow vidni`
raises the same stack, logs in, seeds the corpus through kurji's own upload door,
sets the pose **word** to `screen` before the page boots (a browser is never
*forced* to be one, §1), and drives the page at `1600x1000` and `1920x1080` —
a screen is watched from across a room, and the desktop size is the small case.
Every checkpoint writes a PNG and a row in `measurements.json`, and its
assertions throw (the lane's habit since `tavla-chat`'s `drop-middle`):

- **`idle`** — the computed background is the darkroom's black; one gear path is
  drawn (a non-empty `d`), centred within a few pixels of the viewport; **zero**
  `[href]`, `button` and `[role=button]` under the screen root; the shot's pixels
  outside the gear's own box (plus half its stroke) are black. **And the gear is
  an outline** (2026-11-21): the path's computed `fill` is `none` with a stroke of
  the room's ink, `stroke-width` `0.3` of the path's units — **8.0 px** on the
  560 px gear at `1600x1000`, ~3 px on the 218 px one at `390x844`; the
  **20×20 px middle** of the gear averages **0.0** (a filled gear is the room's
  ink there, ~247), and bright ink is **8.0%** of the gear's own box at
  `1600x1000` (**6.5%** on the phone; the fraction moves a little with the tooth
  phase) — a line around the rim, where a filled disc is ~78%. Under `reduce` two
  reads of the transform 700 ms apart are the same; with motion allowed (the
  second size opens that way, and `morph` asserts it deliberately) they differ.
- **`sound`** — a second page (the hand) writes `play` into `cue/{device}`. The
  backdrop's `currentSrc`, and that response's `content-type` in
  `page.responses`, say **`image/webp`** — the crash's own assertion, made in the
  one lane that sees the bytes that came back; the backdrop's computed `filter`
  is `blur(48px)`; the three transport controls sit inside the middle of the
  viewport, **on the bed's ring** (below); and **the cover is tinted**: the same
  patch of cover shot with the scrim suppressed and with it on averages
  **65.0 → 32.2 (ratio 0.496)** at `1600x1000` and `52.7 → 26.5 (0.504)` at
  `390x844` — a black scrim at `0.5` halves the pixels, which is the arithmetic
  the assertion states.
- **`morph`** — **the owner's own transition** (2026-11-21, §7.3): the bed is
  playing, so the gear is at `0` and the ring at `1`; the hand's **Stop** empties
  it and the same 2 s runs backwards. Shot at ~1 s in **both directions**,
  `opacity(gear) + opacity(ring)` is **0.94** going out (`0.53 + 0.41`) and
  **1.00** coming back (`0.43 + 0.57`), with the bed's cover at the same value as
  the ring — one cross-fade, not two overlaps. The ring is the gear's own box
  (the dial `560×560` at the gear's `560×560`, both on the room's centre to
  0.1 px) and its rim — the band's outer edge, 90 of the dial's 98-unit half-box
  — is `257.1 px` from the centre against the gear's ink `248.1 px` (3.6% out:
  the band lands where the teeth were, and where inside it the wave sits is the
  sound's level). At 2.6 s the room
  is the ring alone (`0`/`1`, one live layer), and after the Stop it is the gear
  alone (`1`, no ring at all, no layer). The gear **turns** with motion allowed
  (two transforms 700 ms apart differ) and stood still under reduce (`idle`); the
  shots' means go **3.4 (gear alone) → 19.8 (half of each) → 31.5 (ring
  landed)**, so the middle is *between* the two ends rather than a cut.
- **`remote`** — **a television's D-pad is the room's keys, not a focus walk**
  (§1; the owner, 2026-11-30: *"can we make the center button play/pause and
  top/bottom buttons not do anything for now"*): no interactive element under
  the stage is a tab stop (`tabIndex < 0`), no control draws a ring (ours or the
  engine's), a real **↓ ↓ ↓ ↑** leaves the focus on the body, and a real `Enter`
  on the ground **toggles the transport** the control's own `aria-label` says —
  not a click on a focused control. Structural proof of the page's half, never a
  remote: Android consumes the D-pad first (`MainActivity.dispatchKeyEvent`) and
  replays it through the bridge, so what a real key code arrives as, and
  whether `KEYCODE_MEDIA_PLAY_PAUSE` reaches the activity rather than the media
  session, is §8's.
- **`note`** — the title appears once as a text row, the props block is *not*
  drawn (`id:` absent from the rendered text), and the body's computed
  `font-size` is at a **room's** reading size (fixed — a phone narrows the
  measure, not the type). **Since C** the note is a layer of its own over the
  bed's cover (the music keeps playing under it, `present-note` below), so the
  props and the words are read off the presentation's layer and not off the
  room's text; **since §7.12's second half** that layer is the house renderer's
  output (`rendered` below), not the body's characters.
- **`video`** — **two elements, one per channel** (C): the presentation's own in a
  `.picture` box, whose `currentSrc`'s response is `video/*` and whose box is the
  viewport's within a pixel, and the shell's one bed element, **paused** under it
  — never a second video for the same record, and never the bed's element
  repainted as one.
- **`fade`** — **the pair, and the only reason this checkpoint exists**: with
  motion allowed (`Emulation.setEmulatedMedia` `no-preference` — `cdp.mjs`'s
  `open_page` turns reduced motion **on** for every flow, so a flow wanting a fade
  must switch it back deliberately), a shot **~1.3 s** into a change and one landed at
  3 s; the assertion is `0 < opacity(mid) < 1` **and** the mid shot's mean
  luminance between the two ends' — a single shot of either end passes with no
  fade at all. Then the same change under `reduce` at 1 s must be **landed**
  (`opacity === 1`): the cut.
- **`echo`** — **the redesign's checkpoint, and the owner's sore thumb**
  (§7.1, §7.7): while the screen plays, the hand's cast panel shows a live strip
  of the screen's own `stage` echo. Two samples ~2 s apart: the clock matches
  `^\d+:\d{2} / \d+:\d{2}$` (**the shape, not a fixed number** — nothing this
  walk wrote), it is **strictly growing** between the samples, the strip says
  `playing`, and it names the screen (the device id: no hand has named one in
  this checkpoint, D). **Since the clock stopped riding the wire**, `--flow
  echo` (`pixels/echo.mjs`) is the sharper cell: the bar moves ~4 s with **no
  echo frame between the samples**, because the page carries the clock. A PNG of the
  hand's strip (`echo-hand-<w>x<h>.png`) and one of the screen (`echo-<w>x<h>.png`).
- **`skip-key`** — **the room's own arrows are the timeline** (§7.3; the owner,
  2026-11-25). Three keys on the screen, and each leg is read **off the screen's
  own element**, not off the strip's echo: the keys land inside one echo beat,
  and an attached hand treats a position it did not ask for as a *drift* and
  corrects it (§7.2) — that correction is a different subject, so the cell reads
  the room's clock and the record in its `src`:
  - `ArrowRight` on `1 of 2` → the bed is track 2 and the strip follows to
    `2 of 2` (`the_right_arrow_takes_the_sessions_next_item`);
  - let it play past ten seconds, `ArrowLeft` → the **same item** at `0:00(±1 s)`
    (`the_left_arrow_goes_to_the_songs_beginning`, measured from ~11–13 s to
    ~0 s);
  - `ArrowLeft` again inside ten seconds → the **previous item** (`1 of 2`,
    track 1 in the element) — `the_left_arrow_goes_to_the_previous_item_inside_
    ten_seconds`.

  PNG `skip-key-<w>x<h>.png` and the hand's panel `skip-key-bar-<w>x<h>.png`.
  **Red proof:** put the focus walk back on `ArrowLeft`/`ArrowRight`
  (`remote_key`'s old `one_of` table) and the walk fails by name —
  `the_right_arrow_takes_the_sessions_next_item — after the right arrow the bed
  is …track 1… and the strip says "1 of 2"`, and both left legs with it — while
  the 10 s boundary itself is a node cell (`stage.test.js::left is this song's
  beginning after ten seconds…`: `10.0` → `prev`, `10.001` → `start`).
- **`session`** — **slice B's cast** (§7.2, §7.7): a hand whose rilti queue holds
  a seeded album (two tagged mp3s, grouped by the box's own probe) taps the
  album's ▶ and casts it through the picker. The screen plays item 1 of the
  session (its `[data-sound]` src is the first item's record), and the hand's
  strip says `1 of 2`, `Slack Tide`, and a clock that **grows**. Casting paused
  the hand's own element, and the hand's **rilti bar is the screen's bar** — it
  says `playing`, the same clock and the same place while the hand's element is
  paused. PNGs: `session-<w>x<h>.png` (screen playing a session item) and
  `session-hand-<w>x<h>.png` (the strip).
- **`skip`** — the hand's **Skip** writes one `skip` intent: the screen moves to
  item 2 (its src is the second record), the strip follows to `2 of 2` /
  `Windward`, and the echo's `index` is 2. PNG `session-skip-<w>x<h>.png`.
- **`paused`** — the hand's transport toggle writes a `pause`: the screen's
  element is `paused`, the echo says `paused`, and the toggle now offers Play.
  PNG `session-paused-<w>x<h>.png`.
- **`drift`** — **the rule and its rate limit** (§7.2): the screen's element is
  forced **4 s** off its echoed position; the hand's `data-cast-drift` hook must
  come back inside **1.5 s** and its correction counter must have moved by
  **exactly one** (`data-cast-corrections`). PNG `session-drift-<w>x<h>.png`.
- **`hand-pick`** — **a field takes the pointer** (§7.13): the owner's
  report of 2026-11-25 (*i can't type on the pair text input or on the name
  input..?*) is a class the lane was blind to, because every run typed with the
  focus handed over. The cell reads the hit test at the field's own centre
  (`document.elementFromPoint`), makes a **real** `mousePressed`/`mouseReleased`
  there (`cdp.mjs`'s `click`, which hit-tests like a person's finger), asserts
  `document.activeElement` is the field, and types **character events** into
  whatever has the focus (`cdp.mjs`'s `type`) — never a `focus()` from the lane's
  side. Since pairing moved to the family page (§7.9), the field it walks to is
  `[data-fed-pair-input]` on `/app/auth/fed` — an *island's* field, not the
  chrome's, so the cell now proves the ordinary road. PNG
  `pair-field-<w>x<h>.png`. **The red proof of a `#chrome` field moved with it**:
  `named`'s cell (`the_name_field_takes_the_pointer`) is the one that now proves
  the card's name field pressable — delete the card's own
  `pointer-events: auto` (`.picker`, §7.13) and the pointer at that field's
  centre finds the chrome behind it.
- **`named`** — §7.4's first half: the first cast opens a one-time prompt
  prefilled with the device id; a hand names the screen, and the strip reads the
  name off the screen's `stage` echo (the screen writes it; the hand only asked).
  **The name prompt is the same pointer cell** as `hand-pick` (`the_name_field_
  takes_the_pointer`, §7.13): it is clicked by the pointer at its centre and
  typed into with character events — the run no longer sets `input.value` behind
  the UI's back, which is exactly what hid the dead field for a release.
  PNG `named-hand-<w>x<h>.png`, and `name-field-<w>x<h>.png` for the panel.
- **`attached`** — **the owner's correction** (2026-11-21, §7.2): a *new* album
  ("Harbour Lights") is started in rilti **while attached** — a real tap on its
  ▶. The screen plays its item 1 (the strip says `1 of 1` / `Breakwater`), and
  **the hand's own element does not play it**: two samples of `[data-sound]` on
  the hand page are paused with the same clock, while the screen's item is on
  the screen. PNGs: `attached-<w>x<h>.png` (the screen) and
  `attached-bar-<w>x<h>.png` (the hand's bar).
- **`one-off`** — **a different medium** (§7.2): a voice note (a seeded sound
  with no album tag, so nobody's session) plays through the hand's one element
  while the bed's clock **keeps moving** — two samples ~2 s apart — and the
  screen is still on its item. PNGs: `one-off-<w>x<h>.png` and
  `one-off-hand-<w>x<h>.png` (the hand's panel).
- **`detach`** — one press: the hand's bar is **its own** again (not `.remote`),
  the screen's clock keeps moving (two samples), and the card says so —
  `Detached — the screen keeps playing.`, its bed's rows gone and `Attach` in the
  `⋯` (`data-cast-detached`). Before the press the card's strip is read for the
  screen's name and its item, because a detached card has no strip to read. PNGs:
  `detached-<w>x<h>.png` (the screen, still playing) and
  `detached-card-<w>x<h>.png` (the card).
- **`reattach`** — one press on `Attach`: the bar is the screen's again
  (`.remote`, playing) and the palm is silent. PNGs `reattached-<w>x<h>.png` and
  `reattached-bar-<w>x<h>.png`.
- **`take`** — detaching's sibling (§7.2): the hand adopts the session at the
  echo's position (within **1.5 s** of the screen's own clock when the button
  was pressed) and the screen is **back at its gear**. PNGs `take-<w>x<h>.png`
  (the gear) and `take-bar-<w>x<h>.png` (the hand's bar).
- **`refused`** and **`superseded`** are not pixels: the hand's own page is read
  for its sentence, and the screen's DOM still shows the second hand's record.

**The focus/background checkpoints** (2026-11-21's owner report — a bar stuck on
the old item "until it randomly syncs when the window is focused", and a GTK
screen replaying its last cue when focused). One cell per promise, both sizes,
`TALEBOX_LANE_SHIFT=970`:

- **`background`** — a hand casts a three-item session, a third page takes the
  foreground so the hand **and** the screen are background tabs, and the hand's
  Skip is pressed there. The screen's echo names item `2 of 3` in **≤ 1.5 s**
  (measured **165 ms** before the fix and **51–333 ms** after — a real WebSocket
  delivers while hidden, which is why the browser is the *less* broken place),
  and the screen is still *playing* while nobody looks: the cell reads **the
  element's own clock** (measured **0.26 s → 2.67 s** in 2.4 s, never paused, in
  a hidden document), not the echo's — a hidden tab's beat is Chromium's to
  delay (measured 566 ms … 1.7 s late on the old 2 s cadence) and sampling it
  short would measure the browser. A second cell holds the other half: **one
  fresh beat since the sample**, within 30 s. PNG `background`.
- **`background-pending`** — the screen's page is **frozen**
  (`Page.setWebLifecycleState`), the app's state when WebKitGTK gives a hidden
  window no JS at all, and the hand starts another item. The bar must keep the
  **echoed** item (`2 of 3`, its title) and say `sending <the requested title>…`
  (`data-pending="load"`, `data-pending-title`) — never draw the request as the
  truth and never fall back to the hand's own queue. PNG `background-bar`. The
  same cell without the fix: no pending mark at all, so a person cannot tell
  the request went.
- **`background-resume`** — the frozen screen is made visible again and the echo
  names the requested item in **150 ms** (≤ 1.5 s), with the request cleared;
  then a `skip` is executed and the **focus path itself** is forced
  (`db.refresh()` — the carried socket's `wake() → refresh()`, which asks every
  open read again). The echo's index must **not move** (a skip is not replayed);
  a real blur+focus must not move it either; and a **new** skip must still move
  it. Before the guard this cell failed exactly as the owner described:
  index `1 → 2` on `refresh()` alone ("focusing the screen skipped again").
  PNG `background-settled`.
- **`pill`** — **one bar, three surfaces** (§2): home's `SoundPill` is the one
  surface that used to read `$sound` alone, while the palm held an older song
  (`Breakwater`) and the cast session was another (`Night Ferry`). Attached, the
  pill says the session's first item and the echo's clock (the cast strip's
  `m:ss` is one of the pill's halves), **not** the palm's older song; its play
  button is a `pause` **cue** — the screen pauses and the palm's element stays
  paused; detaching returns the pill to the hand's own sound. PNG `pill`.
  **Red proof:** point the pill back at `$sound` (six props, `Home.svelte`);
  the cell fails with home's pill reading `Breakwater` while the cast strip
  reads `1 of 3 · Slack Tide` — the bug as it stands.

**The focus/background red proofs**, run and restored:

- (a) **Execute on every arrival** (`screens.js::act` without
  `cue.js::obeyed`): the walk fails by name —
  `a_focus_reread_does_not_replay_the_last_skip` — with the echo's index moved
  `1 → 2` by `db.refresh()` alone, and the follow-up skip then a no-op because
  the replay had already carried it to the last item.
- (b) **A bar with no request state** (`remote$.pending` always `null`, the
  `want_of`/`pending_of` record removed): `the_request_is_visible_in_flight`
  fails with `pending ""` while the screen is frozen and the hand has asked for a
  different item.
- (c) The unit cell `an out-of-order echo neither confirms a request nor strands
  it` (`cue.test.js`) fails if `pending_of` accepts an echo older than the
  request as an answer.

**Slice C's checkpoints** (§7.3, §7.7 C) — the two channels, each number read
*off the screen* (`STAGE`: the layers, the room's one transport, the two media
elements) and *off the hand's strip* (the echo's `present`):

- **`present-cast`** — the bed re-cast from the album's own start, so the note
  below lands over item `1 of 2` rather than wherever B left off.
- **`dismiss-empty`** — **the dead `Dismiss`** (the owner, 2026-11-25: *dismiss
  button doesn't work*). On a live screen with **nothing presented**, a
  `dismiss` is obeyed by `screens.js::end_show` answering `false` at its
  first line: no echo moves, no sentence is written — the press did nothing at
  all. So the cell is the panel's honesty (§7.13) rather than a behaviour
  change: **there is no `[data-cast-dismiss]` while the stage is empty**
  (`nothing_up_offers_no_dismiss`), and — when a build does offer it, which is
  the red — pressing it moves nothing and says nothing
  (`a_dismiss_with_nothing_up_moves_nothing`: the strip's `present` is `""`, its
  place and state unchanged two echo beats later, and the panel's `.said` is
  empty). PNG `dismiss-empty-bar-<w>x<h>.png`. **Red proof** (the old rule —
  `dismissable` = the echo exists): `nothing_up_offers_no_dismiss — the stage's
  present is "" and the panel offers [Pause | Skip | Stop | Play this | Dismiss |
  Detach | Take it with me | Release to its home | Another screen…]`, while the
  run's own line says `Dismiss is offered and moved nothing, the strip is still
  playing 1 of 2` — the dead button, and nothing else.
- **`present-note`** — a **note over a playing bed**: the note's own page is
  walked to through the shell's seam (the hand is already attached, so **one
  press on the page's own button** puts it up), and the top layer is the note while the
  bed's layer is still under it; the bed's element and the echo's clock
  both keep moving (~2 s apart, so the music did not stop for the words); the
  room's transport is a **hairline** — its middle control **42 px** against the
  ring's **110 px** at `1600x1000`, `37` against `85` at `390x844`, and still
  the element `elementFromPoint` finds at its centre; the cover is **dimmed** by
  a scrim at **0.58** that *fades* (`0.56` at ~1.3 s from the bed's own `0.50`,
  `0.58` landed) rather than snapping, and the note itself arrives on the **2 s**
  (`0.74–0.78` at ~1.3 s, `1` landed); the echo's `present` is the note's record.
  PNG `note-over-bed`.
- **`note-skip`** — **a bed action never dismisses a note** (§7.3's owner rule):
  the hand's Skip moves the bed to `2 of 2` (the screen's element is the second
  record, the echo's index 2) and the note is still on top with the echo still
  naming it. PNG `note-skip`.
- **`dismiss`** — the hand's Dismiss takes it down on the same 2 s: the note's
  layer is sampled every 200 ms and goes `1 → 0.97 → 0.90 → 0.79 → 0.64 → 0.44 →
  0.29` while the scrim comes down from the note's **0.58** to the bed's own
  **0.5** (the cover stays a shade down, because the ring is its face now), then
  the top layer is the cover with the **full** (ring) transport, the bed's place
  is untouched (`2 of 2`, and its element never paused), and the echo's `present`
  is empty. PNG `cover-returned`.
- **`still`** — a picture **full-bleed** and **still there after 20 s**: the
  `<img>` is the viewport's own box (`1600x1000` in `1600x1000`), its response is
  `image/webp`, the bed is still playing under it with the hairline, and the echo
  names it. Then the room is read again **20 s later** and the picture is still
  the top layer — the old 8 s hold would have taken it down twice over (§7.3's
  **cast** mode: nothing expires by itself, a photograph included). A hand's own
  **Dismiss** then takes it down and the cover returns. PNGs `image`, `still`,
  `image-returned`. **Red proof** (run 2026-11-23): put the 8 s timer back on a
  single picture (`hold_of` returning a hold for a cast `raster`) —
  `a_presented_picture_is_still_up_after_twenty_seconds` fails by name, *"20 s
  later the top layer is sound (nothing)"*, and so do
  `the_echo_still_says_the_picture_is_up` (*"the strip's present is \"\""*) and
  the two sentence assertions — because a lifetime is a mode and the mode writes
  the sentence (`shows for 8 s, then the reel moves on`, for a cast picture).
  **And its bytes are the room's rung, not a tile's** (§3):
  `the_picture_is_asked_at_the_stage_rung` reads the `<img>`'s
  `naturalWidth`/`naturalHeight` against the viewport — ~**2530×1581 px**
  (`max=2000_2`, 4 000 000 px²) for a `1600x1000` room instead of the **632×395**
  (`max=500_2`) it used to ask, which is larger than the box in both directions.
  **Red: hand a presented picture the facts door's `poster` again
  (`screens.js::truth_of`) and the cell fails by name, with the numbers the
  owner's eye found** —

  ```
  the_picture_is_asked_at_the_stage_rung — the picture's bytes are 632x395
  (249640 px) for a 1600x1000 room (1600000 px): UPSCALED
  ```
- **`present-video`** — **a video is exclusive**: one live layer (no cover behind
  it, and the bed's layer is not in the stage at all), the bed's element
  **paused** while the clip plays, and **resumed at its own position** (`13.3 s`)
  when the clip ends and the cover fades back in. PNGs `video-exclusive`,
  `video-returned` (and B's `video` checkpoint keeps its two-element count: the
  presentation's one element and the bed's).
- **`reel`** — **rilti's queue castable as a reel with items of other kinds**
  (§7.3): a session of `[picture, picture, track]` is put on the hand's queue
  (rilti's shelf is kurji's *audio* rows, so a reel of pictures has no tab yet)
  and cast with the panel's own **Play this**, so the cue is still the hand's.
  The screen draws item 1 as an **image** (`image/webp`, full-bleed), the **reel's
  own clock** (`REEL_MS`, 8 s) moves the reel on **by itself** to item 2 (a
  different picture — the src changes, no hand pressed anything), and the hand's
  Skip then draws item 3 as **sound** on the bed (`3 of 3`). PNGs `reel-item`,
  `reel-next`, `reel-track`.

**§7.12's checkpoints — the record's own page presses.** The old per-item
*Present on…* is gone (the owner's answer 4: *"yes definitely"*), and so is the
floating corner act that replaced it (resettled 2026-11-26, §7.12): each
checkpoint below walks the hand's page to the record where it lives — through the
shell's own seam, **without a reload**, so the screen this hand was last on
survives — reads what the **record's own button** binds (`[data-cast-page]`),
presses it **once**, and answers the card only when there is no screen yet. The
button's witnesses are `data-cast-record` / `-kind` / `-title` / `-act` / `-said`,
and the sentence they carry is `cast_of`'s own:

- **`picture-on`** — the hand **opens the picture in kurji's own viewer**
  (`/app/kurji/k/{id}`: the landing a search hit, a notice or a chat's picture
  opens — `apps/kurji/Record.svelte`), and the inspector's `Cast` binds that
  picture (`raster`, its name). One press sends it to the screen the hand was on.
  The screen draws it full-bleed (`image/webp`, the viewport's box) over a
  **playing** bed with the hairline, the echo names it, and the strip says `a
  picture over the music`.
- **`video-on`** — the same road for a video: **exclusive** (one live layer, the
  bed paused) and the bed **resumed** where it was when the clip ends.
- **`note-on`** — the note's **own page** (`/app/chunk/edit/{id}`): the editor's
  square icon door binds `{id, note, title}` and one press puts it on the screen.
  The note is drawn as line 1 and the body over a playing bed, with no props
  block, and the strip says `a note over the music`.
- **`sound-on`** — a sound opened in the viewer is a **bed** record: the button's
  sentence says *it takes the music's place on the screen*
  (`cast_of("audio").act` is `play`, not `present`), and the screen's bed becomes
  that record — the bed's element's src is the sound's own, which is the
  assertion.
- **`page-on`** — a record the box cannot read (`text/markdown`: `kind_of` is
  `unknown`) is presented too, and the screen draws **no element at all** — its
  id and one sentence — while the bed keeps playing (§4's drawer). This is the
  kind that proves the table has no hole in it.
- **`sound-in-a-note`** — **a sound written into someone else's words**: a note
  whose body embeds a record (`(audio/{id})`, the twins' own markup) is opened on
  chunk's page and its preview pane asked for (a device setting, off by default).
  The body's strip is the house's and **carries no act of its own** (a note body
  gets no act); the strip's play button starts the sound, and the page's press
  **stays on the note** — the record the page is. One press then makes the wall
  draw the note.

Each of these is reached by a real navigation (through the shell's seam, not a
reload) and a real press, so a record whose own page bound nothing would fail
here rather than pass on a store seeded behind the panel.

**The second half — the note's own promises, and the page's press** (the owner's
three findings, 2026-11-26). Each is its own checkpoint, and its own shot:

- **`rendered`** — a note whose body holds a heading, bold, a list and a link is
  presented from its page; the wall's layer draws `<h2>`, `<strong>`, three
  `<li>` and an `<a>` with the link's `href`, and the literal `##` appears
  **nowhere** in the layer's text. **Red proof** (run 2026-11-23): draw the
  body's characters instead of its rendering (`Note.svelte`'s `{@html html}`
  replaced by `{body}`) — `a_note_is_drawn_rendered_not_as_markdown` fails by
  name, *"the note drew h2 [], strong [], 0 li, 0 link(s)"*, and
  `and_no_markdown_characters_are_left_on_the_wall` with *"the layer's text still
  holds '##'"*.
- **`live`** — while the note is still presented, a `PUT /chunk/chunks` writes a
  new body; with no reload and no re-cast the wall's own layer redraws with the
  new words (`shipping forecast`) and the old ones are gone, and the echo's
  `present.record` is unchanged: the note grew on the wall.
- **`scroll`** — a note taller than the room: the room reports its body as
  `data-note="scroll"` at `data-note-plain="crawl"`, its own plan
  (`data-note-distance`) is the distance the box can travel, the body's
  `scrollTop` **moves down** over 4 s at the reading rate, and it reaches its
  last line and **holds** there (1.5 s later the same number). The lane shoots
  `scroll`. **A crawl is an animation, so this checkpoint asks for motion**
  (`prefers-reduced-motion: no-preference`) *before* the layer arrives — every
  page opens at `reduce` (`cdp.mjs`), `Note.svelte` cuts there by its own
  promise, and the full walk was only ever green here because `present-note` (an
  earlier unit, about a note over a bed) leaves the screen at `no-preference`. A
  cold `--only scroll` therefore sat at `top: 0` of 801 px with the plan right
  and `data-note-plain="cut"` (run 2026-11-24): the unit's own word, said in the
  unit.
- **`still`** — above.
- **`reel`** — an **album** (a note with the `album: v1` marker and three
  pictures) is opened in kurji's album view, and a reel is a **session**: it is
  the card's *Play this* that sends the `load` (`cast_of` has no verb for a
  session, §7.12). One press slideshows the three: item 1's picture is on the
  wall, and **without any hand pressing anything** item 2's arrives **8 s**
  later (`REEL_MS`), the second picture's own src.
- **`corner`** — from the note's page, with a screen **already used** (the hand
  is attached), one press on the page's own button puts the note on that screen: the
  echo's `present.record` becomes the note with **no nomination** around the press
  (a `MutationObserver` watches the press's own frame: `data-cast-nomination` is
  never drawn), **and the card is still the screen's** (`data-cast-device` is the
  screen). Both readings are needed: `data-cast-nomination` is drawn only in the
  card's *picker* branch (a hand with no screen), so a press that nominated while
  keeping its device would draw no nomination at all and reading it after the echo
  was green by construction. **Red proof** (run 2026-11-24): make
  `Cast.svelte::cast_asked` forget its screen and open the picker — then send
  anyway, so the room still gets the note — and
  `one_press_on_the_page_puts_the_note_on_a_screen` fails by name: *"the echo's
  present is \"undefined\"; the press asked no question (nomination false → true)
  and the card stayed the screen's (device \"\", attached true); the note landed"*.
  The first attempt patched only `cast.js::ask_cast` to open the card and the
  checkpoint stayed green, which is how the blind witness was found. The page
  holds **zero** `[data-present-on]` buttons: the per-item act is gone.

**Slice D's checkpoints** (built 2026-11-24), the home, the pin and a name that
outlives the page — every one of them taking its number off the **echo's own
row**, read from the hand's socket, beside a picture of the room:

- **`pin`** — the picture is nominated on its own surface (§7.12's road) and the
  picker's row offers **Pin** with a title that says *what it will pin*; the
  press writes one `pin` cue and casts nothing. The screen draws the picture
  full-bleed with **no transport** (a home is nobody's bed), the echo's `home` is
  the record, and the echo's `present` carries **no `until`** — a pin does not
  end, which is §7.5's one difference from a cast, visible as the absence of a
  field. The strip says `home: vidni-picture.png`. PNG `pin-<w>x<h>.png`, the
  picker `pin-picker-<w>x<h>.png`.
- **`name-survives-reload`** — the screen's page is **reloaded** (a fridge
  rebooting) and comes back drawing its pin, because its `home` is on the echo it
  re-reads; a hand's picker then still says the name that hand gave it
  (`Kitchen 1600` / `Kitchen 390`), not the device id — the gap this slice
  closes. The same row says `held by <who>`: the pin was an act, and the hand
  that wrote it holds the screen (§7.4). PNG of the row
  `name-survives-reload-…`.
- **`home-after-cast`** — a second picture is presented from its own surface the
  way §7.12 presents anything: it **takes** the screen, and when the hand takes
  it down (`dismiss` — a cast has no clock now, §7.3) the room is the **pin**
  again — not a gear, not nothing. Two numbers, `cast` and `home`. PNG
  `home-after-cast-<w>x<h>.png`.
- **`release`** — the same landing, asked for: the second cast is up and one
  press on the strip's **Release to its home** writes `release`; the echo's
  `home` is unchanged (a release never changes the home, it puts the screen back
  on it), its `session` is empty, and the room is the pin's picture again. PNG
  `release-<w>x<h>.png`.

**Slice D's four red proofs**, run and restored, one line each:

- (a) **a screen that forgets its own name** — drop the name out of the boot
  read (`if (!screen_name && row.name) screen_name = row.name` in `boot_read`):
  `name-survives-reload` fails by name — **"the reloaded screen's name in a
  hand's picker"** — with the picker's row reading `nunup-batun-1600`.
- (b) **a pin that ends like a cast** — pass `reel` as well as `pin` to
  `hold_of` in `present_truth` (so a pinned picture is held 8 s): `pin` fails by
  name — `a_pin_does_not_end_and_the_echo_says_so` — with the echo's `present`
  carrying an `until`.
- (c) **a cast's end that lands on nothing** — delete the `draw_home()` at the
  end of `end_show`: `home-after-cast` fails by name — **"the screen to
  come back to its pin"** — with the room empty after the dismiss (`layers:
  []`).
- (d) **a release that is heard and does nothing** — give `act`'s `release` its
  own case that only re-echoes: `release` fails by name — **"the screen to go
  back to its home on a release"** — with the second cast still on the screen.

**D's witnesses in the box:** `db/cue.rs`'s
`the_pinned_verbs_carry_their_home` (a pin of a record, a reel and the gear; a
pin with no home, with both a record and a session, with a blank record and with
a session standing outside its items — each refused in a sentence),
`a_home_rides_the_echo` (all three shapes round-trip through the stage row, and a
home the box cannot read is refused on the echo too) and
`authority_expires_after_thirty_minutes` (`AUTHORITY_MS` is 1 800 000, and the
edge: held one millisecond before, nobody's at exactly thirty minutes).
`socket.rs`'s `a_load_carries_a_session_and_the_word_list_stays_closed` now
witnesses the other half — a `pin` with its home and a `release` alone both
reach the box over a real socket and leave **one** cue row, while a word this
build does not know is still refused and stores nothing. `cue.test.js` holds the
hand's side without a browser: `a home is the gear, a record or a reel — and a
hand reads it in one phrase`, `the stage echoes the home, and the strip says
where a release lands`, `pin and release are closed verbs, and a pin carries its
home` and `authority is the last hand, and it expires after thirty minutes`;
`stage.test.js` holds §7.5's one difference — `a pinned picture is held for ever,
and a pinned reel keeps going` — beside the half that must not move (a **cast's**
reel still stops at its last item).

**Slice E's checkpoints** (built 2026-11-25) — the two promises that keep a
screen from doing something nobody asked for, and that tell the hand why nothing
happened:

- **`stale-cue`** — a screen of its own (`nunup-dulok-1600`,
  `nunup-dulok-390`) boots at its gear; a hand's press writes a `play` whose
  `at` is **ten minutes** in the past (the hand's clock is moved for that one
  press — the same proof D's authority cell and `cue.test.js` use for their
  thirty minutes, and the honest shape of a hand whose clock is behind), and the
  room does not move: nothing is drawn (`live: []`), there is no bed element at
  all (the screen never played anything, so `@stores/sound` never minted one),
  and the hand's strip says `paused`, `0:00 / 0:00`, nothing over the
  bed, and is not left `sending…` — an old request is answered by the echo it
  never got. Then **the wake**: the same page reloads and its boot subscription
  hands it the same ten-minute-old row; the room is still its home and the cue
  row is untouched (still that `play`, same `at` — the screen wrote no
  `refused`). PNGs `stale-cue-<w>x<h>.png` (the room) and
  `stale-cue-picker-<w>x<h>.png` (the strip).
- **`error`** — the hand's queue is a session of one record the box has never
  had (`babab_zonok`), cast with the panel's own press: the stage draws §4's
  sentence (the id, and no element), the echo carries `error: "unknown"`, and
  the strip says `won't play: the box has no such record`. After the **4 s**
  beat the room is its **pin** again (the picture the D steps pinned it to) and
  the word is still on the echo — it is *why* the room is home — with the
  sentence still on the strip. PNG `error-<w>x<h>.png` (the room),
  `error-picker-<w>x<h>.png` (the hand).

**Slice E's two red proofs**, run and restored:

- (a) **a stale cue obeyed** — the `if (stale(row)) { … }` guard in
  `screens.js::act` disabled and nothing else changed: `stale-cue` fails by name
  at both its cells — **`an_old_cue_is_not_obeyed`** and
  **`and_the_hand_s_strip_says_nothing_new`** — and at the wake's
  **`a_waking_screen_renders_its_home_and_writes_nothing`**, with the bed's
  element playing the ten-minute-old record:
  `its element {"src": "…/bubuv_nadob_sihom_luhok", "paused": false, "time": 0}`,
  the room's layers `[]` on the first read and `["sound"]` after the reload, and
  the strip saying `playing`. That is the owner's bug in one line: an old row is
  a video starting to an empty room.
- (b) **a refusal with no name** — `stage_error = ""` instead of `word` in
  `screens.js::failed`, and nothing else: `error` fails by name — **"the hand's
  strip to say why"** — 15 s after the sentence went up, because the echo
  carries no `error` and the strip (which draws the *echo*, never the hand's own
  request) has nothing to say. The cell it protects is
  `a_record_that_will_not_play_writes_its_name`; the sentence, the fade home and
  the echo's home were all still right, which is what makes the missing word the
  one difference.

**E's witnesses in the box:** `db/cue.rs`'s
`a_row_older_than_two_minutes_is_no_state_to_adopt` (`CUE_STALE_MS` is 120 000;
one millisecond short of two minutes is the room, exactly two minutes is not,
ten minutes is not — and the reader is handed the age the box measured, not a
clock to subtract), `a_skewed_writer_lands_and_the_box_stamps_its_own_clock` (a
screen an hour ahead or behind is merged under the box's stamp, served fresh
with `age_ms`, and listed) and
`the_echoes_error_is_a_closed_word_and_a_clear_is_a_clear` (`media` and `unknown` round-trip through the
stage row, a JavaScript stack is refused in a sentence, and an ordinary echo
carries no word at all). `cue.test.js` holds the hand's side:
`a row older than two minutes is not content, and the edge is exact` and
`an error is a closed word, and a hand reads it as a sentence`;
`expiry.test.js` holds the store's wiring — the two numbers, the staleness guard
**before** the execute-once mark and its `to_home()`, the echo's `error` field,
the closed set at both ends, the 4 s beat, what clears the word and what must
not, and the strip's own line.

**What C's checkpoints had to be told** (harness facts, each found by a
checkpoint failing first, and each now a comment where it lives):

- **The screen must be the page in front before a press whose fade the walk
  means to read.** Chromium does not animate a hidden tab's layers: a class that
  changes on a background page lands at its end value at once. The note's
  *arrival* already sampled after `foreground`, which is why it always showed a
  fade; the **dismissal** did not, and read `[1, 0, 0, …]` — three runs went into
  looking for the wrong bug. Now the walk brings the screen forward *and then*
  presses the hand's Dismiss (`dismiss`).
- **A leaving layer must not be moved in the DOM.** `vidni.js::next_layers`
  first returned the leaving layer *before* the arriving ones, so dismissing a
  note re-ordered the stage and chromium treated the moved node as re-inserted —
  `opacity` jumped to `0` with the class on it. The layers are ranked by channel
  (the bed, then the presentation) and the leaving one sits **under** the
  arriving one in its own channel: no node moves, and the fade runs
  (`vidni.test.js`'s `a note is a second layer over the bed` holds the order).
- **A strip is a row, and a row is a beat behind the screen's own element**
  (§7.1): the row a `load` writes is written before the new bed has a clock, so
  the `session` checkpoint now waits for the echo's `playing` row before it
  compares the hand's bar with the strip — the comparison is bar-against-strip,
  and a bar one row behind its own strip is the row's age, not the bar's
  mistake.
- **The corpus's pictures and its clip are `mandelbrot` frames, not colour
  fields.** A two-colour gradient photographs as another blurred cover, so the
  shot could not show that the room *is* a picture (or a video); two scales of
  one fractal are two visibly different stills (and one reel beat away from each
  other), and a moving fractal is a clip the shot can tell from the cover. A
  third scale is the album's, so a slideshow of three really moves twice.

**Slice C's two red proofs**, run and restored, like B's:

- (a) Make a **bed action dismiss the note** (`screens.js::skip` passes
  `clears: true` to `play_item`): the walk fails by name —
  `a_bed_skip_does_not_dismiss_the_note` — with the top layer back on the cover.
- (b) Make a **video not pause the bed** (drop the `sound_pause()` in
  `set_presentation`'s video branch): the walk fails by name —
  `the_bed_is_paused_under_the_video` — with both elements playing at once.

**§7.10's way out: the checkpoints** (built 2026-11-22), each a number, a
picture, or both:

- **`pose-hold`** — **while a sound plays**, a real mouse press held on the
  cover's own ground for 2.4 s opens the sheet: `[data-vidni-sheet]` is up, its
  words are exactly *This device is a screen* and **Switch to hand** (a `dialog`
  role, a close, `rgb(20,20,20)` on the app's own font), and the bed's element
  **kept playing** — the clock ran **3.83 → 5.34 s** at `1600x1000` and
  **3.78 → 5.29 s** at `390x844` in the 1.5 s the sheet stood (the point: the
  sheet is not a pause). PNG `pose-hold-<w>x<h>.png`. Escape dismisses it, and
  the walk goes on.
- **`pose-idle`** — the main screen back at its gear (after `take`): the same
  hold at the room's centre, the sheet up (PNG `pose-idle-sheet-<w>x<h>.png`),
  then a real press on **Switch to hand** — the page applies the word at its
  load (§1), so the lane asserts the **shell is back**: `#island` is drawn
  (display `block`, a child mounted), `body[data-vidni]` is gone,
  `.vidni svg.gear` is gone, and `localStorage`'s `talebox:pose` went
  **`screen` → `hand`** at both sizes (a browser tab is the honest test: same
  origin, no app bridge). PNG `pose-idle-back-<w>x<h>.png`.
**§7.10's red proof**, run and restored:

- (a) Raise the hold threshold so no timer can reach it (`hold.js`'s `HOLD_MS =
  1e9` — eleven days, past the lane's 2.4 s press): `pose-hold` fails by name —
  **"the sheet never came up"** — because the hold's timer never fires and the
  cover stays a cover. (Removing the section's `on:pointerdown` fails the same
  line; the threshold was the smaller edit and was what was run.)

**§7.10's witnesses in the box:** `db/cue.rs`'s
`a_pose_is_the_devices_own_word_and_it_stays_out_of_the_row` holds that the row
carries `auto` · `screen` · `hand`, refuses every other word in a sentence that
names the three, and **never keeps a word naming another author**;
`socket.rs`'s `a_pose_row_is_the_devices_own_word_and_leaves_the_room_alone`
holds that the device's own write lands (one stage and one word, `stage`
unchanged, no note, no `stage` ping), that **a hand's write is refused with the
row as it stood**, and that a word outside the three stores nothing.
`pose.test.js` is the device's side without a browser: a kept `screen` survives
the boot **and the box replaying that device's own older word**, a browser's
`turn("hand")` writes the device's own row and keeps the word, and a word
written after the load is applied at the next one. `cue.test.js`'s
`hearing a pose:hand cue calls the pose turn exactly once` holds the pure half:
one `pose:hand` row, one `turn("hand")`, and a row that is not a pose writes
none. `hold.test.js` holds the gesture's four cells:
a hold of ≥ 2000 ms fires once, a tap does not, a hold starting on a control
does not (and a press that wanders past 12 px is a scrub), and a second hold
while the sheet is up does not stack.

**§7.9's pairing: the checkpoints** (built 2026-11-25).
`node web/e2e/pixels/shoot.mjs --flow vidni-pair --sizes 1600x1000,390x844`
raises the stack, opens `/app` on a page with **no session at all** (the lane's
cookie deleted), and pairs it from a second page holding the lane's login — the
real box, the real 60 s clock, and an Ed25519 key the page mints with
`crypto.subtle`. The hand has a **browser context of its own**, so its pose word
and device id cannot overwrite the screen's kept ones. Per size:

- **`pairing`** — `[data-pair]` is up while `/auth/user` reads `public`: six
  characters on the box's alphabet at a computed **171 px** at `1600x1000` and
  **62.4 px** at `390x844`, in a box that fits the viewport; the QR is a `<svg>`
  of > 100 characters, **340×340** on the desk and **234×234** on the phone,
  square within 2 px; the hint names *Screens → Pair a screen*; no island
  (`display: none`), no gear (`.vidni` absent); the ground is `rgb(0, 0, 0)`.
  PNG `pairing-<w>x<h>.png`.
- **`reroll`** — the code is **left on the wall until the box's own 60 s ends**
  (no mocked clock); the pose re-mints and draws different six characters with a
  later expiry than the one `localStorage` held. PNG `reroll-…`.
- **`expired`** — **the checkpoint the lane's refusal predicate is proved on**:
  the hand types the dead code into its Pair a screen field and the box answers **`That code has expired. The
  screen will show a new one.`**, and the same `POST /auth/pair/{old}/approve`
  from the hand's own page is a `403` carrying that plain sentence — never
  `"AuthError"`, never JSON. **The negative control runs in the same
  checkpoint**: the same `refusal()` predicate is handed the *live* code's `200`
  and must answer `null`, so a green line here cannot be a constant. PNG
  `expired-…` (the hand).
- **`wrong-code`** — `ZZZZZZ`, which never existed: the same shape of no, by UI
  and by API, `403` and *That code isn't on this box.* PNG `wrong-code-…`.
  (`expired` and `wrong-code` are cells inside the `reroll` step — one page,
  one clock — so the flow has four marks and six pictures; the two refusals
  are photographs of a step that was already standing there.)
- **`paired`** — the hand types the live code: the box enrols the screen's own
  key and holds a member session; the screen's next poll collects it (the
  `Set-Cookie` is a login's), the page reloads into the gear, and `/auth/user`
  says `alice` while `[data-pair]` is gone. PNG `paired-…`.
- **`forgotten`** — **Forget** lives on the family page's roster (§7.9): the
  screen the hand admitted has a row — its name, its key's short form, when it
  was admitted — and one press forgets it (PNG `forget-door-…`). The box answers
  `hasok_lumig forgotten. It will ask for a code again.`, the row leaves the
  roster, the screen's next load is nobody's — it draws the pairing pose again,
  with a fresh code — and the hand that pressed it is still signed in. PNG
  `forgotten-…`, and `measurements.json` keeps the device, the sentence and the
  session the reload read.

**§7.9's two red proofs**, run and restored at `1600x1000`:

- (a) **a refusal predicate that fires on anything** — `refusal()` had its
  `403` and JSON guards dropped, so the live code's `200` body counted as a
  sentence: the walk failed by name —
  **`the_refusal_predicate_does_not_fire_on_a_live_code`** — with the live GET's
  `200` called a refusal.
- (b) **a code no one could read across a room** — `Pair.svelte`'s `.code` set
  to `font-size: 12px`: the walk failed by name —
  **`the_code_is_legible_across_a_room`** — reading `font 12px` and a box
  `45×12`, so the 171 px the checkpoint reads is the assertion, not a
  stylesheet accident.

**C's witnesses in the box:** `db/cue.rs`'s cells hold
that the ten closed words still refuse the four that are not built
(`the_closed_words_still_refuse`), that a `present` carries its target and a
`dismiss` none (`the_presentation_verbs_carry_their_target`), that a presentation
rides the echo and leaves the bed's session and index alone
(`a_presentation_rides_the_echo_and_leaves_the_bed_alone`,
`a_dismiss_leaves_the_beds_session_and_index_alone`), that a later echo carrying
no `present` clears the one that was up
(`a_later_echo_without_a_present_clears_the_one_before_it`), and that a reel
carries each item's `kind` (`a_reel_carries_each_items_kind`); `socket.rs`'s
`a_load_carries_a_session_and_the_word_list_stays_closed` witnesses the same on a
real chunk, with a word outside `db::cue::VERBS` still refused.

**What the lane had to be told** (each a harness fact, not a design change, and
each found by this checkpoint failing first): a **cast is the gesture**, so the
lane's chromium runs `--autoplay-policy=no-user-gesture-required` — a screen is
told to play by a hand over the socket, and no tap ever lands on its page; a
headless box has **no sound card**, so it also runs `--disable-audio-output` —
without it the element reads `playing: true` and its clock never leaves `0:00`;
the corpus's two sounds are **two minutes each** (`ffmpeg`'s one pass with
`-shortest` ended the whole output with the cover, a 0.99 s "song" no clock can
move in — and thirty seconds ran out under B's pause, skip and drift checks, so
those would have been testing a track's end instead); they are **one tagged
album** (`artist`/`album`/`title` in the file's own ID3 tags, read by kurji's
probe) so rilti's shelf can group the hand's queue, which is why `vidni` runs
the stack's one binary — rilti is not a service a per-service stack raises; and
each size's screen needs **a name of its own** — a shared name means the first
size's `cue` row is still the second size's on boot, which is exactly right of
the box and wrong for a checkpoint that opens on the gear.

**The row-count witnesses.** The two rows are counted where they live, so the
one-row bug cannot come back quietly: `db/cue.rs`'s cells hold that a stage write
cannot clear a cue and a cue write cannot clear a stage, that the picker lists
fresh `stage` rows only, and that a stale stage drops out while its cue survives;
`load`'s session round-trips intact, a later `load` replaces it **whole** (no
merging of items), and a session is bounded at 100 items with an index of its
own; the socket cells
(`a_stage_write_cannot_clear_a_cue_and_no_note_appears_either`,
`a_load_carries_a_session_and_the_word_list_stays_closed`,
`the_directory_lists_fresh_stage_rows_only`) witness the same on a real chunk,
with `read.counts() == (1, 1)` per device and `read.get_chunks("john").len() == 1`
— two more rows and still no note, no history step. The lane's first red proof
is the same pressure from the other side: comment the screen's echo tick and the
walk fails by name ("the hand's strip has no clock"), because the strip has no
row to read.

**Slice B's two red proofs** are named failures, not prose. (a) Make the
screen's `skip` a no-op (`cue.js::request_of` answers `none` for `skip`): the
walk stops at "the screen did not move to the next item". (b) Make
`session.js::correction_of` answer `null` while the walk still forces its 4 s
offset: the drift checkpoint fails by name — "the drift came back inside 1.5 s"
— with the echo still four seconds out; the correction counter stays where it was,
so the storm-and-single-seek check fails with it. Both were run and restored.

**How to run one checkpoint.** The walk is a registry of units, each a
`{ name, setup, body }`: the body drives only the gesture the checkpoint is
about, and the setup writes that checkpoint's precondition through the box's
own doors — the stores, the panel's real presses, a socket row, or a page
reload — so a unit can start from a cold page instead of standing on the forty
that came before it. `--only <substring>` (repeatable) is that run, matched
against the checkpoint's name; `--sizes` still chooses the room. One
checkpoint from cold is a minute, not a walk:

```
TALEBOX_LANE_SHIFT=907 node web/e2e/pixels/shoot.mjs \
  --flow vidni --only still --sizes 1600x1000
```

The whole walk is the same units in order, their setups no-ops where the walk
already stands — a checkpoint added or changed costs its own unit.

**The corpus is a recipe, and it is cached.** Every run lands the same ten files;
`MEDIA_RECIPE` in `pixels/vidni.mjs` is the recipe's name *and* the directory's
own name under `.tmp/pixels/.vidni-media`, so a run that finds it finished does
no ffmpeg at all, and a cold one prints where its fixed minute went (`files`,
`upload`, `probe`, `notes`, `warm`). The bytes are as small as the checkpoints
allow: no assertion reads a video's dimensions or its frame count — only
`paused`, `currentTime` and `duration` — so the moving clips are 480x270 at 12
and 24 fps, while the long one keeps its 45 s, because §7.3's transport needs a
clip that outlasts four checkpoints. The sounds keep their two minutes: a track
that runs out under slice B's pause, skip and drift correction would test
something other than the thing each checkpoint names.

**`--flow vidni-web`** is that same screen reached the way a person reaches
it: a browser hand opens `/app/auth/account`, taps **Screen** on the row, and
the word is kept in `localStorage` (the row still reads it, because a browser
is a page and takes the word at its next load); the tab then boots with the
lane's boot script removed, so the pose comes from what the row kept. A second
page is the hand: its picker must not offer the screen while it is a hand, must
offer it by name once it is one, and must not offer the hand asking; then the
sound, the fade, the note and the video are cast to it through the same buttons,
and a cue addressed to a stale screen since made a hand is refused by that
device. Its checkpoints are `settings`, `kept`, `boot`, `picker`, `sound`,
`fade`, `note`, `video` and `refused`, with the same assertions as above —
except that since C the `note` and `video` ones are read off the **two
channels**: the note is a layer over the bed's cover (not the cover's own
text), and the video is the presentation's own element with the bed paused
(`2 elements (1 presented)`, its box the viewport's).

One source guard rides beside it, because a broken pose should fail without a
browser: `web/apps/talebox/shell.test.js` already regex-reads `shell.scss` for
the dive's rule and the paper's fade, and gains `body[data-vidni]`'s black, the
`2s` opacity transition and its reduced-motion cut.

The four slices, §5's list cut into shippable pieces:

| slice | what it produces | its proof | the owner's word |
|---|---|---|---|
| 1 | the device fact: `device.json` beside `device.key`, the Kotlin hardware answer, `resolve()`, the account page's row | `resolve()`'s tests — no touch answers `screen` and offers no switch; a television answers `screen`; a tablet remembers its answer — `agent test app`, and a shot of the pose with the word forced | none |
| 2 | the pose and the fade: `Shell.svelte`'s branch, `body[data-vidni]`, the gear at room size, the stage and its 2 s fade | the `idle` and `fade` checkpoints; the `shell.test.js` guard | none |
| 3 | one verb end to end: the cue row on chunk's table with its generated JS copy (the redesign later split it into `stage/{device}` and `cue/{device}`, §7.1 — **the `cue` row since retired: a write goes to `stage/{device}`**), the picker on the hand, the screen's reader | two hands fold to the later (`superseded`); a hand addressed answers `refused`; a chunk test that the row is no record and never enters the journal; the `sound` checkpoint | Q2 — whether the box keeps a cue at all |
| 4 | a note and a video over the same verb, `kind_of` as the one check, `unknown` drawing no element | the `note` and `video` checkpoints; a unit test that a cue claiming `raster` for a probed video draws nothing; `agent test` on the web suite | none |

## 7. The redesign (2026-11-21) — the room is state, and one intent is left

**What was wrong, in one sentence.** The screen's `here` heartbeat and the hand's
intent are *the same last-writer-wins row*, so every heartbeat overwrites the
hand's "play X" with the screen's own "here" — the row stops saying what is
playing, and a hand has nothing to read. The screen only looks in sync because it
keeps local state. The owner's report on the built slices names the same thing as
the sore thumb: *"what's it playing, where's it at? that should be made available
to the hands"*.

### 7.1 One row: the stage is the room

| row | written by | shape | law |
|---|---|---|---|
| `stage/{device}` | **a hand's act, or the device's own beat** — **the box stamps `at`** on accept; the device is the one writer of the sample anchors (`bed.sampled_at`, `show.sampled_at`) and of its own `error` | `{at, by, age_ms?, name?, idle, bed, show, error?}` | **per group**: `bed`, `show`, `idle`, `name` — and the device's own `error` — are each **patched** — a field the act does not name stands, `null` clears one — and each stamped with the **box's** clock when it lands, in arrival order (§7.2); the row's own `at` is the last accepted act's stamp |
| `pose/{device}` | **the device itself** — no hand may write it | `{word, at, by}` | LWW by `(at, by)` on the device's own clock; **the one home of the pose** — the device's word on the box, and the stage row has no field for it (§7.10). A write naming any other author is refused |

Both stay on chunk's memory-only table (`db/cue.rs`): never in the graph, the
journal or a backup, never replicated as facts. **Neither is a record**: the two
maps live in `db/cue.rs::Cues` and are deliberately absent from `DBData`, so a
box that restarted owes nobody a replay — a screen re-echoes its row on boot and
a hand re-casts. The resources are `Chunk::Stages = stage`, `Chunk::Stage =
stage/{device}` and `Chunk::Pose = pose/{device}`; there is no `cue` row.

The row, in full — this is the whole of what a client may read:

```
{
  at, by,                   // THE BOX's stamp of the last accepted act (ms), and its author
  age_ms?,                  // how old that stamp was when this row was served — freshness, not skew
  name?,                    // the screen's name, a hand's word (§7.4)
  idle: "gear" | {kind, source} | {record, kind},   // what it shows at rest (§7.5)
  bed: {                    // what is PLAYING through
    kind?: "album" | "playlist",   // the list's kind; absent = a lone record
    source?: string,               // the list's key, resolved by its OWNER
    record?: string,               // a lone record's id (no list)
    index: number,                 // which item of the list
    position, duration,     // the DEVICE's seconds …
    playing,                // … and whether the element was running …
    sampled_at,             // … ON THE DEVICE'S OWN CLOCK: the anchor a bar ticks from
    at                      // the BOX's stamp of the act that last named the bed
  },
  show: null | {            // what is SHOWN over the bed
    record?: string, kind?: string,          // a single record (a note, a picture, a film)
    list?: {kind: "reel", source}, index?,   // a slideshow: its list, its own index
    position?, duration?, playing?,          // a film's clock — the device writes it (§7.3)
    sampled_at?,                             // the device's own anchor for it
    at, until?          // the BOX's stamp of this group, and a stepped list's hold
  },
  error?: "" | "media" | …             // a refusal's name (§7.6, a closed set)
}
```

- **`bed` is what is playing through it.** `position`, `duration` and `playing`
  are the element's *real* clock, and the **device** is their one writer: the
  beat every 15 s (`STAGE_BEAT_MS`) says where the element was at
  `bed.sampled_at`, **the device's own clock** beside the seconds it measured.
  The group's `at` is the box's stamp of the act that last named it, and is
  never extrapolated from: a bar between beats is the page's own arithmetic on
  `sampled_at` (`session.js::bar_at`), so a throttled timer costs a hand a stale
  *sample*, never a stale second.
- **A write is a patch at the groups it names** (§7.2): `bed` and `show` carry
  only the fields an act changes, and the box stamps each group it names with
  its own clock and remembers the author — the group's `at` is **the box's
  merge stamp**, and the device's own anchor rides beside it as `sampled_at`.
  The row carries the group's `at` and one `by`. The row's own `at`/`by` are the
  last act's, and are **not** authority: a device's beat is an act too, so
  `held by` is the reader's memory of the last row a hand wrote (§7.4).
- **A device's clock names the body it was read from** — `bed.body` beside
  `position`/`duration`/`sampled_at` (`show.body` for a film's clock). A clock
  sample is a reading of *one body*, and the body is not on the row a sample
  lands on: arrival is the order (§7.2), so a sample composed while the row
  named item 0 can be folded onto item 1 after a hand's `skip`, and the new
  track would start at the old one's second (the end-of-track jump
  `web/common/stores/room_race.test.js` pins). So a patch that names a clock
  also names the body as **the box knows it** — a list's `kind`/`source` plus
  its `index`, or a lone `record`; never the item's record id, which the client
  resolved from the list and the box has never heard of. The box compares it
  with the body that stands and, on a mismatch, **leaves the clock fields
  aside**: not an `Err` — a stale sample is not the writer's fault — and the row
  that stands is the answer. **`body` is a guard, never a value**: no row stores
  one, and a writer that does not send it has its clock applied as before.
  **One spelling, both ends**: the page's `wire_body` is `{kind, source, index,
  record}` with the half a shape does not use said empty, the box's
  `Body`/`Body::plain` are those four fields, and `cue.test.js` reads the Rust
  struct's own field names so the two cannot drift in silence.
- **A press is drawn before the box answers, and a clock it moves is anchored at
  the press** (§7.15, `cue_read.js::drawn_row`). The hand folds its in-flight act
  over the row it read, and the drawn row is **as old as the act** (`heard_at:
  at`, `age_ms: 0`), so `cue_age.js::row_at` reads the drawn second from the
  press and not from the sample it was drawn over. A press that **starts** a
  clock draws the second the bar was showing and climbs from the press (a `play`
  on a paused row, a `skip`); one that **stops** it freezes where the bar stood
  (a `pause`, a film's toggle); a **`seek`** draws its target, ticking from the
  press on a playing row and frozen on a paused one. A clock the act did **not**
  name is carried to the same instant (§7.3), and an anchor the act names is the
  act's own (`sampled_at: 0` — `present`'s new body — never ticks). The box's
  echo is what lands next, on the number the glass already shows: no jump in
  either direction (the owner's recording, 2026-11-30: play drew `0:28` for two
  frames over a paused `0:23`).
- **`show` is what is up over it** (§7.3): a note, a picture or a film, or a
  **reel** stepping through a list it names. `null` is nothing up, and it is
  said by the field being there — a reader never tells absence from silence.
- **`idle` is the screen's floor** (§7.5): the gear, a list it plays through
  (a photo frame's reel) or one record (a fridge's list) — the pin the stage
  paints first and a cast is drawn over (`screen.js:440-465`, `vidni.js:82`),
  never a value that only exists while nothing is cast.
- **`error` is the device's own word** (§7.6): the name of what it last
  refused, on the row a hand already draws. **The pose is not on this row**
  (§7.10): `pose/{device}` is its one home — the device writes its own word
  there, so there is no stage field to fill and none a reader could find stale.
- **A listen the device performs is a `rilti` fact, never a row**
  (`docs/rilti.md` §1, 2026-11-29): the bed's element is what sings a list cast
  to a screen, so the device half reports the play itself
  (`web/common/stores/screen.js`'s `claim_listen`/`left_bed`, in
  `web/apps/rilti/report.js`'s one shape) to `POST /rilti/played` — one fact per
  track start, sent when the track is left (`done`/`skip`/`stop`), best effort.
  A page's two halves never both claim one listen: the half that started the
  body on `@stores/sound`'s one element is the half that reports it.
- **The picker is the fresh rows and nothing else** (`STAGE_FRESH_MS` = 45 s of
  **age**): there is no other device directory here, and freshness is served,
  not subtracted — the box hands each row over with `age_ms` (its own clock
  minus the row's `at`), the page adds the time it has held it (`heard_at`), and
  no reader's clock is ever compared with a writer's. **A write's notice carries
  the row it is about** (`stage/{device}`) — a page applies it instead of asking,
  and the writer's own socket skips it, its reply being that same row
  (`common/src/socket.rs`) — **and the roster's notice (`stage`) carries the
  list**, the same rows the read answers (one helper, `slepau/chunk/src/socket.rs`),
  when the row a picker **draws** moved — a screen appearing, its `name`, its
  `idle`, what it plays, whether it is playing, its `show`, its `error`, and its
  **clock** (a beat's sample, a hand's seek) — never for a write that only
  re-stamped a group. **Unlike the row's notice, the roster's reaches its
  writer** (`SocketCtx::broadcast`): a reply carries one row, a picker draws the
  list, and a hand that pauses a screen is exactly who must see that screen's
  picker change — the row notice is the one its author skips. **The box's own
  rule is `before != listed(now)` over the row minus the box's stamps**
  (`db/cue.rs::drawn`: the row's `at`/`by` and each group's `at` are the merge
  order, and the served `age_ms` is recomputed on every answer, so a fold over
  either would re-list for nothing a person can see): a beat re-sends the list
  because the clock it draws moved — the same notice that keeps a screen inside
  the hand's fresh window — and a seek re-sends it because its own write moved
  it. **`db/cue.rs::Cues::apply` is the truth**, `common/stores/room.js` models
  the same rule (`room_roster.test.js`, `room_listing.test.js`), and **the page
  keeps no second spelling of it: a listing write sends two value notices — the
  row and the roster — and the page asks nothing for either**; a bare ping is
  still a ping (`apps/chunk/store.js`, `apps/chunk/store.test.js`).
- **A burst of writes is one frame per resource** (`slepau/chunk/src/socket.rs`):
  the box holds an applied write's `stage/{device}` and `stage` notices for
  **`NOTICE_FOLD` (40 ms)** and sends the window's **last** value once, so the
  owner's pause — the hand's press and the screen's own echo of it, 2 ms apart in
  the trace, each re-listing the roster — leaves one row (the echo's) and one
  list instead of two of each. The window is **per resource**: two screens moving
  are two rows, never one. The skip law is folded with it: the last writer's
  reply is the final row, so that one connection's row frame is the one skipped,
  an earlier writer never claimed anything and must hear the echo, and the
  roster is broadcast to everyone including its author. Nothing stale can leave
  it — only an applied write holds a notice, a redelivery holds none — and the
  reads are untouched, so a page that missed a frame still asks; the price is
  named, a notice is late by at most the window.
- **A read is asked at the open, once** (`common/stores/socket.ts::request_sub`):
  a subscription asks the moment somebody listens to it, but a read made while
  the wire is still dialing **is not queued** — `on_open` re-asks every
  listening read the instant the dial is up, and the queue is flushed right
  after it, so a queued read was the same frame twice in one tick (the owner's
  devtools: `{"resource":"stage"}` twice in a millisecond on a page load). A
  **write** made before the open *is* queued, and lands once, because nothing
  else would send it — and so is the one read no open re-asks (a push-fed view,
  `request_on: false`). Every reconnect is the same rule: each listening read
  is asked once per open, never twice.

### 7.2 An act is state, and the list is a reference

**A write is an act, not a verb**: `{at, by, …only the groups it changes}`,
where the groups are `bed`, `show`, `idle` and `name`. There is no verb list on
the wire, and nothing is *executed* — so nothing can be executed twice. An act
of `null` is a press that asks for nothing this build can say (a `skip` with no
list to step, a `seek` with no position), and the caller writes no row at all.

**`bed` and `show` are patches.** An act names only the fields it changes, and
the stored group keeps every field it did not name: a `skip` that moves the index
does not forget the album it is skipping inside of, and a film's clock can tick
without the record under it being restated. **A field named as `null` is
cleared** — which is also how a group changes shape, since a bed cannot be a
list and a lone record at once:

| verb | the act |
|---|---|
| `load` | `{bed: {kind, source, record: null, index, position, duration: 0, playing: true}}` — **a list names its second when the act names the body the palm holds** (`hand.js::held_second`, read by `cast`: a list a palm played back to a screen, and the panel's `Cast` of the hand's own queue — the device starts the item and seeks to that second, `screen.js:935`), `0` for a fresh cast — and **no `show`**: a new bed is not a new screen, so a note or a picture that is up stays up over it (§7.3). A **reel** is not a bed: it loads as `{show: {list: {kind: "reel", source}, index, record: null, kind: null, until: null}, bed: NO_BED}` |
| `play` | naming a record, `{bed: {kind: null, source: null, record, index: 0, position: p, duration: 0, playing: true}}`; with no record, `{bed: {playing: true}}`. **A play names its second when the act names the body the palm holds** (`hand.js::held_second` — a body that was playing here and is no queue's item, and the `Cast` press that brings its own body: `carry: false` used to name no second and start the item at `0:00`) and otherwise starts at the record's first second — the second has to ride *this* act because a screen seeks only when a patch names one (`screen.js:801`, `:885`), and a `seek` sent after the `play` landed while the element was still loading and was applied to nothing (2026-12-03) |
| `pause` | `{bed: {playing: false}}` |
| `seek` | `{bed: {position: s}}` |
| `skip` | `{bed: {index: i+1, position: 0, duration: 0, playing: true}}` — and **nothing at the last item**: a list is not a ring, so a skip at the end asks for nothing (the act is `null`, and the caller does not press) |
| `stop` / `release` | `{bed: NO_BED, show: null}` — **the two verbs write byte-identical groups** (`cue_acts.js:253-254`); what differs is the *hand*, and it is not in the act at all: a `stop` is this hand letting go of the screen (`hand.js:644-646`), a `release` leaves the attachment standing. **No hand presses `stop` any more** (2026-11-28): the panel's one press that empties a screen is `Empty it` — a `release` — and `stop` is *take it with me*'s departure alone (`queue.js::take`), where the let-go is wanted. A press that quietly detaches beside an explicit one was two words for one act, and the silent half was the one nobody could see |
| `present` | `{show: {record, kind, list: null, until: null, position: 0, duration: 0, sampled_at: 0}}` — a body is a new clock: the old film's seconds and their anchor must not stand on the new one |
| `dismiss` | `{show: null}` |
| `clear` | `{bed: {…NO_BED}}`, and **`show` is not named**: a body that reached its end leaves the bed and keeps whatever is up over it. **No hand presses it** — the screen writes its own `clear` when its element ends (`screen.js:1595-1611`) |
| `present_toggle` | `{show: {playing: …}}` — a film's own play/pause, and `null` unless an **exclusive** show is up: the film's clock is the film element's, so the act is the word alone |
| `present_step` | `{show: {position: the film's own second ± s, playing}}` — a **target**, not a sample: a hand has no element, so its ±10 s is measured from where the film would be now (`expected_at`) |
| `name` | `{name: "Kitchen"}` (`null` or `""` un-names it) |
| `pin` | `{idle: {record, kind}}`, `{idle: {kind, source}}`, or `{idle: "gear"}` — **and the screen is taken with it**: `{bed: NO_BED, show: null}` (`cue_acts.js:311-312`). The box parses the `idle` as the gear, a list `{kind, source}` or a record `{record, kind?}`, and refuses a value naming both (`db/cue.rs:193-230`) |
| `pose` | `{word}`, one of `auto`, `screen`, `hand` (`cue_acts.js:322`). **No hand presses it either**: the device says its own word (`@stores/pose::turn` → `say`, `pose.js:166-176`) and the box refuses an author that is not the device the row addresses |
| a device's sample (the beat, the re-anchor after a seek it obeyed, the one a start writes) | `{bed: {body, position, duration, sampled_at, playing?}}` — `body` is the guard §7.1 describes: the body the seconds were read from, left aside with them when it is not the body that stands; a film's is `{show: {body, position, duration, sampled_at, playing?}}` |

**Those fifteen are the closed list** — `web/apps/talebox/cue_acts.js::act_of`'s
switch and nothing else (`cue_acts.js:133` through `:323`); a verb is the surface's
word and the act beside it is what the box hears. **`attach` and `detach` are not
verbs**: the attachment is the hand's own page state, taken by `load`, by a
`play` that names a record and by `present` (`hand.js:640` — a cast that names a
body makes that screen the hand's, the owner's fork 1: *"a cast to a screen makes
it the screen you're on"*), given back by `stop` (`:646`), and
it writes no row — `screen_door.js::take` re-reads the roster, claims, hands the
palm's body over when one is playing (`hand.js::hand_over`, the one act beside
this one) and attaches, and **the attachment itself writes nothing**
(`screen_door.js:71-79`). **`pin` is not a word on the wire
either**, and neither is any other verb: a row has no pin field, only an `idle`
(§7.5, `slepau/chunk/src/db/device.rs:67`). **Two of the fifteen have no hand
press**: `clear` is the screen's own act at its own element's end, and `pose` is
the device's own word about its own hardware — a hand has no business saying
either, and the second is refused at the box if it tries.

`record: null` is "a lone record becomes a list" and `source: null` its inverse;
`list: null` steps a show back from a reel to one record; `idle` and `name` are
whole values, so there is nothing to patch field by field — `{idle: "gear"}` is
the un-pin and `{name: null}` the un-naming. **A patch that merges into a group
nobody could draw is refused** (a show with neither a record nor a list, a bed
that is a list and a lone record at once), and the box keeps the row it had; a
patch that names every field is an ordinary patch, which is what a device's beat
and a `load` are.

**A pause is the intent alone** (the one-clock pass): a hand has no element, so
it names the word and the device stops where its own element is — a second
written from the hand's extrapolation would seek a screen by its skew. The same
is true of a film's `present_toggle` (`{show: {playing: false}}`);
`present_step` is the one seek, and the `position` it names is a **target**, not
a sample (the device draws that second and anchors `sampled_at` on its next
echo).

**The glass is not the wire, and its clock is anchored at the press** (§7.1's
drawing): a `play` on a paused row draws the row's own paused second and climbs
from the press, a `pause` freezes the second the bar read, and a `skip`/`seek`
draws its target from the press — so the echo lands on the number the glass
already shows and the projection is never a jump the echo has to correct. None
of that drawing is sent: the act carries only the word (and a seek's target).

**The merge rule, and it is the whole of the law.** For each group an act names,
the box merges the patch into the group that stands and remembers **that group's
`{at, by}`** — **its own clock**, the instant it accepted the act, and the
author who wrote it. The writer's `at` is the **act's identity**, never a clock
the box compares:

1. **Arrival is the order.** An act that arrives late still lands: it is a screen
   that was asleep, or a hand whose press took the slow road, and its words are
   news the room has not had. It cannot half-apply (an act names the groups it
   changes and lands whole), and a late sample of an old bed cannot move the
   note that is up (it does not name `show`).
2. An act may name **two groups at once**, and then it lands whole: a `stop` is
   `{bed: null-fields, show: null}` in one act, so a reader never sees a dead
   picture over a bed that is gone. **A bed-setting act names the bed alone**
   (`load`, `play`, `skip`, `pause`, `seek`): it cannot touch the show, so a
   picture or a note that is up plays on under the new bed — the owner's ask of
   2026-11-28.
3. A **redelivered act is idempotent** — the same clock, author and words is the
   same act, and the box keeps the last eight it accepted per screen to know one
   (`ActId`, `SAID_KEEP`). A resubscribe, a focus re-read or a reconnect cannot
   re-stamp the room, so an idle page cannot ping itself forever. Two presses in
   the same millisecond with different words are two acts: both land, in arrival
   order.

**The page's fake box keeps the same three laws** (`common/stores/room.js`, and
`room_merge.test.js`): an `until` change is a **choice** (it re-lists the
roster), a **refused act stamps nothing and does not advance the box's clock**,
and a **redelivery does not re-stamp**. The box's own cell
(`db/cue.rs::the_three_merge_laws_a_page_must_keep`) names the same three
statements, so the second implementation cannot drift alone.

A group's own `at` (`bed.at`, `show.at`) is **the box's stamp of the act that
last named it**, and the device's own clock rides beside the seconds it measured
as `sampled_at` (`bed.sampled_at`, `show.sampled_at`). The two are not
interchangeable: `at` **orders**, `sampled_at` **ticks** (a bar extrapolates
from it, `session.js::bar_at`). A patch that moves a position without a sample
of its own is an **intent** and does not tick: `BedPatch::onto` clears the anchor
(`sampled_at: 0`), and the device re-anchors on its next beat. **The page's own
drawing is not that wire value** (§7.1): a drawing anchors the second it draws at
the press, on *this page's* clock, and never sends that anchor. `show`'s absence
and `show: null` are two different words: untouched, and taken down.

**A clock sample names the body it was read from** (§7.1): `bed.body` — and a
film's `show.body` — beside `position`/`duration`/`sampled_at`. A sample is
folded onto the newest row, so one composed before a `skip`'s answer and
delivered after it would otherwise become the new item's second; the box compares
the body with the one that stands and **drops the clock fields** (`position`,
`duration`, `playing`, `sampled_at`) on a mismatch, landing nothing at all when
the patch named nothing else — no `Err`, because a stale sample is not the
writer's fault and the standing row is the answer. The body is the box's own
identity (a list's `kind`/`source`/`index`, or a lone `record`), never the
item's record id: that id comes from the list's owner and the box has never
heard of it. A writer that does not send `body` — every client before the field
— has its clock applied exactly as before.

**The box records who wrote each group; it does not police who may.** The
per-group `{at, by}` is the box's own record of the merge, but it publishes only
the row's one `by` — the last act's — and after one beat that is the device
itself. A hand's `held by` is therefore the reader's own memory
(`hand.js::claim`'s `spoke`), which is the last row a hand wrote. **Who
may write what is a client rule**: a device's beat names the bed it is playing
and nothing else — an echo that restated `show` or `idle` would overwrite a
hand's act with the device's older idea of it, and the merge would let it,
honestly, because a later arrival wins.

**A list is a reference, never a copy.** A `bed` names its album's or playlist's
own key (`{kind, source}`) and a `show` or an `idle` names a reel's
(`{kind: "reel", source}`); the list itself — its items, their titles, their
artists, their order — stays with the service that owns it, and is resolved there
(kurji's album key, rilti's playlist key). So the box holds no catalogue: it
cannot say what track 3 of an album is, and that is the point — one copy of a
list, at the end that owns it, so no bar is ever drawn from a copy the box kept.
The session shape that used to ride the wire (`{id, kind, key, title, items,
index}`) is gone with the verbs, and with it the box's item bound: there is
nothing left to bound. **A page that resolves one keeps a copy, so it keeps the
events that move it** (`web/common/stores/lists.js`): a playlist change the page
itself wrote (`apps/rilti/lists.js::save`), a cast that names the list again,
and a bed whose list kind changes each speak one `forget_list`, and a read that
was **refused is never cached** — a failure says nothing about the list, and a
page-long `null` was a bed dead until reload (`room_lists.test.js`).

**Which screen a hand is on is the hand's own, and it has one truth.** What the
box holds is a *reading* (`stage/{device}`); what a hand is *on* is page state,
and it is `attached$` (`@stores/queue`) alone — the store a start reads and *take
it with me* writes when it carries the room's music out of the room. **One truth
for which screen: `attached$` alone; a bar cannot outlive it; `attach$` is the
reading's facts.** `@stores/bar`'s `attach$` (`{attached, name, quiet,
taken_at, held_by, held_at}`) is those facts and never a second vote on which
screen: the pose, the name and the door row all come off `attached$`, and a fact
is the bar's only while `attach$.attached` names that same screen — so a stale
reading lends no name and no quiet to another. And when `attached$` empties — a
detach, a takeover, a take — the one open reading closes and the facts stop
naming a screen, **on that store's own edge**, never as the side effect of a
write that may not be sent. The owner, 2026-11-28: *"it seems rilti's attach and
the shell's are disconnected somehow?"* — the room and home said *detached*
while rilti's bar still read the screen (pose `landing`, `waiting for the
screen…` under the screen's name, and a door row that said *Attach*), because
the second writer of `attached$` (a take) let go locally and reached the only
closer there was through the `stop` it sent that screen. Two truths, one press,
and the second one drawn from the wire.

**A screen playing a record is not an attachment** (2026-11-29). A record's own
face — kurji's inspector's dial, a grid tile's strip — asks a second question
beside the bar's *what is this hand on*: **is this record playing on a screen,
and where**. That answer is the roster's (`@stores/bar::playing_on`, off
`@stores/hand::screens$`), because the bar has none while this hand is not
attached to that exact screen (`hand.js`'s claim publishes `remote$` only for
the screen a hand is on — and that gate is the bar's semantics, unchanged). The
fold reads a `stage` row and never writes `attached$`: following a screen is
*seeing* it, not joining it, so it is no second vote on *which screen a hand is
on*. A **list** bed names no item ids either (they live at the list's owner) —
but it names a *list*, and the page that asks resolves it once, at the owner,
and keeps the answer: **`@stores/bar::bed_at`** caches one entry per
`(kind, source)` above `@stores/lists::items_of`, so the bar's own fold and the
roster's question read **one** resolution (a screen cast an album is followed by
that track's own player), a roster of ten screens on one album is one read, and
a surface never asks per frame. A row with no transport names no clock — the
honest edge the pure fold keeps.

**`blank` is the screen's nothing, and *not yet* has its own word.** A bed that
names a list is **playing a track of an album**, and the item's words are the
list owner's — so until they land, the bar says `reading the list…` and, when the
owner answers nothing at all, `the list is gone` (a refusal, not a blank). The
fold keeps the state: `blank` (a gear or an empty bed, no presentation), beside
it `unresolved` and `gone`; `channels_of` folds them into the words
(`cue_said.js::LIST_WORDS`), and no surface re-derives any of the three. The
transport follows the body the bar can **name** — a list whose item is unread
lends none (`press.js`'s own rule: a list this page has not resolved names no
item to step to), and the session is the reference's `kind:key` from the first
echo, so a container's ring follows the screen before the read lands.

### 7.3 The stage has three channels

The owner: a screen following a hand *"should probably keep playing music while
the user navigates to a chunk … and the screen should show the note WHILE playing
that music, though this probably wouldn't be true for a video/movie"*.

**The third is the idle — the floor** (§7.5). It is painted first
(`vidni.js::next_layers`, `web/apps/talebox/vidni.js:82`), it is the pin's
drawing or the **gear** where nothing is pinned (`VidniStage.svelte`), and a cast
is a widget over it: a **record** pin stays under everything
(`web/common/stores/screen.js:1537`), and the gear is the idle channel's *empty*
value, never an overlay that appears when the room is quiet. The one thing the
floor changes about this section's table is the bed's **shape**: a screen with an
idle value set wears the **hairline** and the corner's now-playing line for its
music, because the fullscreen player belongs to the screen with **nothing
pinned** (`stage.js:297` `drawn`; the owner, 2026-12-06).

| item kind | channel | the bed | the stage draws |
|---|---|---|---|
| music / audio | **bed** | replaced by the new item | the blurred cover at its **50% scrim** + the **ring player**, grown out of the gear |
| note / text | **present** | **keeps playing** | the note, rendered, over the cover's **0.58** scrim; the transport fades to a hairline |
| image | **present** | **keeps playing** | full-bleed, until something replaces it or a hand dismisses it |
| video | **present, exclusive** | **paused**, resumed when it ends | full-bleed; no cover behind it |

> **How a hand's bar draws two of them at once** — one name, one clock, one
transport, one place, one act, and the loud line always the channel the clock and
the transport belong to — is `docs/ui/rilti.md` §12. This section owns *which
channel a kind rides*; that one owns *how a bar spells the pair*, because the
defect it fixes was a fold (`@stores/bar::bar$`) naming one channel and drawing
the other's seconds.

**Whose clock it is, is one answer for the room and for a record's own face.**
A face following a screen (`@stores/bar::playing_on`, §7.2) wears this table's
channel, never a pick of its own: a film's own clock while a film owns the
screen, the bed's under a still (the music is still playing under it), and a
picture alone follows nothing — a still has no clock, so its row's `transport`
is false and the record's player is its own element again.

**The phone's card is the room's card** (`@stores/card::card_of`). A lock
screen or the media notification is not one element's advertisement: while a
screen stands it draws the bar's two lines — the loud channel's name and clock,
the faint channel's phrase (`a picture over the music`, `the music, paused`) —
and the presentation's sleeve where one stands; detached, it is the hand's own
`@stores/sound`, which is the truth there. **A record the bar names but has no
word for** (a presented film, a title-less echo) wears its own name, the rung
`@comps/SoundPill` climbs (`@stores/facts`'s answer, or the id until the door
speaks): the fold takes it through the publisher, because a pure file may not
ask a store. One answer for *what is on* is the
reason the fold is not inside `sound.js`: that file owns an element, and the
room is `bar$`'s. While a screen holds something the card's keys are the bar's
four presses (`bar_toggle`/`bar_seek`/`bar_prev`/`bar_skip`), so a headset's
pause is a cue at the screen — never a second body started in the palm — and its
arrows are the bar's arrows whichever word the OS called them by
(`previoustrack`/`nexttrack`, `seekbackward`/`seekforward`); detached, they are
the element's own. Two facts ride the wire so no button is drawn dead:
`can_prev`/`can_next`, which the fold answers through `press.js::prev_meant`/
`next_meant` — the same fold the bar's glyphs and the room's arrows ask, so the
card cannot draw a press the bar does not have. **The clock is anchored, not
re-sent**: the room's second is a
sample a beat old, the OS interpolates from what it was told, and the card is
said again only when the fold disagrees with the running anchor by more than a
second (a seek, a jump, a pause) — a per-beat publish would be a lock screen
whose clock steps back once a second. A press from the card anchors at the
pressed second, and the echo confirms or corrects it.

**A drawing moves one channel and carries the other** (§7.1's projection). An
act names the group it changes, but a row is drawn at the act's instant — so
when the drawing re-ages the row at the press, a clock the act did **not** name
is carried to that same instant: a picture arriving over a playing bed leaves
the bed's clock at the second the bar was drawing (and running from there), and
a film's toggle leaves the bed under it at its own. A paused channel is its own
number already and is left as it stands.

Rules the owner settled:

- **A bed action never dismisses a note** — and **a new bed does not take what is
  on top down either**. Skip advances the bed and the note stays, and a `load` or
  a `play` of a song lands on the bed group alone, so a **note or a picture stays
  up with the new music playing under it** (the owner, 2026-11-28: *"make the
  screen not change the view to the music when setting a new bed and instead keep
  showing the cast (what's on top)"* — *a picture over the music* is the design's
  own state). What takes a show down is an act that **names** it: `dismiss` (a
  hand), and `stop`/`release`/`pin` (§7.2's table).
- **Anything with a clock that runs out is cleared** (the owner, 2026-11-28:
  *"keep this as a rule for the screen if something is playing when it finishes
  playing, its cleared. Example if a movie finished playing we either go to the
  next item or if we're at the end clear and go back to the gear… this doesn't
  apply to stills or notes/chunks"*). A bed item and a **film** alike: when it
  plays out, the list it belongs to decides — **the next item takes the screen**
  (a bed's item, and a film's `show.list`/`show.index` is a list too); at the
  end of its list, or for a lone record with no list at all, the record is
  **cleared** — the group emptied by naming its body fields `null` (§7.2's
  patch, never a pause at the end, never a replay), and a screen with nothing
  else up rests at its **home** (§7.5 — the gear, or the pin the floor draws).
  Nothing is written as an `error`: a
  finished list is not a refusal. A still or a note has **no clock**
  (`cue.js::transport_of`, `bar.js::transport`), so it never finishes: it stays
  until a hand replaces or dismisses it, and a record cleared under a still or a
  film leaves that thing standing.
- **A video owns the screen** until it ends or a hand stops it; a bed item never
  interrupts one. **One predicate says what an exclusive channel is**
  (`stage.js::exclusive_of`): the echo's film clock, the bed's pause, the cover's
  absence and the drawing's drawer all ask it, never a `"video"` literal — a new
  exclusive kind is one table's edit and the bed already knows to stop
  (`screens.test.js` pins that the store spells no kind itself).
- **A lifetime is a mode, never a kind** (the owner, 2026-11-26: *"images show
  for a certain # of secs then disappear; chunks stay indefinitely… But what if I
  want to pin an image or show a slideshow of images?"*). One rule, three modes
  (`stage.js::mode_of`):

  - **cast** — one thing, presented because a person pressed: it lasts until
    something replaces it or a hand dismisses it. **Nothing expires by itself,
    for any kind** — the old 8 s image hold is gone, a photograph included.
  - **reel** — a slideshow (a session of pictures): it advances on its own
    clock, `stage.js::REEL_MS` = **8 s** per presented item, which is where the
    8 s rule lives now. A video still ends at its own end, and a reel's track is
    advanced by its element.
  - **pin** — a cast that survives a dismiss and the hand walking away (§7.5).

  The reasons `screen.js::end_show` answers in, one per mode: a **cast**
  ends on `dismissed` (a hand) or `home` (a release/stop) — never on a clock,
  and **never on a new bed**, which names no `show` at all; a bed *item* that is
  not a sound is not a cast — the drawing the bed itself made is the one its next
  body takes with it (`bed`); a **reel** ends each item on `held` (its own clock,
  then the next item) and its last item is where it stops, while a video's
  `ended` is its own end; a **pin** ends on `held`/`ended` and is redrawn or
  looped, never taken down by a dismiss.
- **The bed's own transport is the ring** (§1): one transport, not two — the
  centred strip is gone, the dial is the same three buttons' home, and the
  *hairline* it becomes under a note or a picture is the same three buttons,
  thinner — a **quiet cluster in a corner**, never a bottom-centre strip: a
  picture with a video player's bar reads *as a video* (the owner, 2026-11-26).
  That corner also wears the sound page's own now-playing line (title, artist,
  album, `position / duration`). A video's own transport is still the video's,
  and it is a guest.
- **The gear is the idle channel's empty value** (§7.5): idle → playing and
  playing → idle are one **2 s** cross-fade in place — the bed's layer fades over
  the floor (or the floor's layer fades in under the bed's leaving one), so
  `opacity(gear) + opacity(bed) ≈ 1` throughout. Under `prefers-reduced-motion`
  both directions are the cut this section's one duration always becomes — never
  a second duration. It is **drawn by the stage's floor layer** (`VidniStage`,
  `web/apps/talebox/VidniStage.svelte:71`), so the floor is always painted; what
  stays conditional is its **clock** — a gear behind a cover is the floor, not a
  face, and it does not turn for a room nobody is looking at (the owner,
  2026-11-27: *shouldn't the screen hide the gear so its not eating DOM and
  rendering when it doesn't have to?* — `VidniGear.svelte`'s rAF reads `up`,
  `top_of`'s answer).
- **The buttons never move.** The ring may carry progress (its played arc and
  head follow the clock), but the three controls sit still while it does: a
  control moving under a hand is a bug, and the lane reads their boxes 1 s apart.
- **A video's transport is a guest** (the owner's report, 2026-11-21: *"when
  playing a video the controls stay stuck in the middle of the screen
  obstructing the video view"*). The same three controls, on a strip along the
  **bottom** of the room: a gradient scrim to black, no 1px rule and no corner
  pill (that cluster is the hairline's shape, not a film's) and the buttons
  left at sofa size.
  It is **away by default** and comes back on a gesture — a pointer move or a
  tap on the stage, or any of the keys `remote_key` and the hold already read —
  then leaves after **three seconds of nothing** (`stage.js::STRIP_MS`): one
  reach from a sofa, long enough for a person to find the control they want,
  short enough that the picture gets its middle back while the person is still
  watching. **A different thing on the stage** puts it away at once. **A paused
  video keeps its controls** — the one asymmetry with playback: a picture with
  no controls is a room nobody can start again from a remote, so `playing` off is
  `shown` on whatever the clock says.
- **Away means unfocusable, not transparent.** `opacity: 0` is still a button a
  tap finds, so an away strip is `visibility: hidden`, `inert`, `aria-hidden`,
  `pointer-events: none`, and a tap at a control's own centre lands on the
  picture. Its buttons are `tabindex="-1"` in every shape, shown or away — the
  strip is reached by the room's keys, not by a focus (`transport_shown`,
  `Vidni.svelte`).
- **A reel does not loop** unless it was cast from a source that loops; a *pinned*
  reel may loop (7.5).
- **The arrows are the timeline, and the vertical pair is nothing** (the owner,
  2026-11-25: *pressing right/left on the screen should skip a song not just
  forward 10s or so … right always skips forward, left goes to beginning of song
  except in first 10s in which case it goes to the previous song*; and 2026-11-30:
  *"top/bottom buttons not do anything for now"*). On the
  **bed** a song is the unit: `ArrowRight` is the session's next item — the act a
  hand's `skip` sends (`@stores/screens::skip`), and a screen with no session
  steps +10 s — and `ArrowLeft` is `stage.js::left_of`'s answer: the song's
  beginning, or the item before it while the song is in its first `LEFT_MS`
  (10 s, pinned at both ends by its own cell: `10.0` is `prev`, `10.001` is
  `start`; the first item has nothing before it and lands at 0). A **video keeps
  ±10 s**: its unit is the second, not the song, and a presented video is no
  session's item to step to. **The four presses are one fold**
  (`common/stores/press.js::press_act`): the bar's ⏮/⏭ and the room's arrows are
  the same act over the same state, so the phone and the television cannot answer
  one song two ways — a bar's ⏮ that always named the item before (built before
  this fold) was that divergence, at 1:30 into a song as readily as at 0:02. The
  ring dial keeps its own arrows (it is a slider, for a hand with a keyboard),
  which stop propagating; **no D-pad lands on it**, and the vertical pair is
  nothing (§1, 2026-11-30).
- **A song change inside one session is not a cover change** (the owner,
  2026-12-06: *"cover doesn't fade in/out if it's the same cover"*): a list's own
  sleeve (`lists.js::items_of`'s `cover`) dresses every item it walks through, so
  the bed's layer is the **same layer** across an album — its item moves on and
  its 50% scrim never passes through a copy of itself (`vidni.js::next_layers`,
  through `utils/media.js::same_cover`). A *different* picture is the cross-fade
  this section's table owes, and its bytes are asked for the moment the item is
  named (`Vidni.svelte::sync`), so the arriving layer is drawn while the old one
  is still on the glass.
- **A face changes shape, it does not blink** (`@comps/Waveform`): the old
  record's numbers stay in hand (`@stores/peaks` keeps every answer for the page
  session, and a queue warms the record it is about to play) and the next are
  blended into them over 380 ms (`@utils/peaks::blend` — both resampled to the
  box's own column count, so two payload lengths morph whole). The room's ring
  and every bar's strip do this; `prefers-reduced-motion` cuts it.
- **Every change is the 2 s fade** (§5), including a note arriving over a cover
  and the cover returning after it.

### 7.4 Names, authority, takeover

- **Hands name screens.** A screen has almost no input ("touch and go"), so the
  name is a hand's `name` intent onto the `stage` row; the screen never writes
  it. The idle gear wears it as a whisper.
- **A name outlives the screen's own page.** The row's one writer is the screen,
  and a fresh page used to forget `screen_name` and re-echo without it, so the
  picker fell back to the device id and a fridge tablet that rebooted was
  nameless until somebody renamed it. **Built, so:** at boot the screen
  **re-reads its own last `stage` row** once and keeps what it finds — the name,
  and the home (§7.5) — because the box already holds that row (`Cues`), the name
  on it was a **hand's** (the screen is not naming itself), and freshness is
  45 s (`STAGE_FRESH_MS`), far longer than a reboot. The read is subscribed
  **before** the page's first echo and the two ride one socket in order, so the
  box's answer is the page before this one; the read accepts only a row **older
  than that first echo** (anything newer is the page talking to itself) and
  **re-says** the row the moment it settles, because a screen that had not said
  it was up yet would be a screen no picker offers. Because `name` is a **group
  of its own** with its own stamp (§7.2), the boot read and the page's first
  echo are one row with two stamps: the beat does not name `name`, so it cannot
  overwrite it, and a hand that renames the screen a second later still wins.
  **And the box keeps it for good now**: `name` is a durable fact in chunk's
  spine (`docs/persistence.md`, "The room's durable facts"), so a *box* restart —
  longer than any freshness window — no longer costs the screen its name; the
  boot read still spares it one round trip, but the name is the box's to keep.
  - *Why not a name a screen writes for itself*: §7.11's fourth answer stands —
    a screen is touch and go, and naming is a hand's.
- **Authority is the last act a hand wrote** (§7.2), told apart by `by`: the box
  stamps each group and records its author but publishes only the row's one
  `by`, so the hand's own page keeps the last row a hand wrote
  (`@stores/screens::claim`'s `spoke`) and that is what `held by` names. A
  second hand sees **`held by <who>`** on the screen's row and on the strip
  (built: the picker reads one row per screen while it is open, and the strip
  reads the row it already holds), and takes over with one press — any press at
  all: the box's arrival is the order (§7.2); the loser is told "another hand
  took the screen"
  (built). **Who may write what is a client rule and not the box's**: the box
  merges what it is told and remembers who told it, so a device that echoed a
  group it does not own would overwrite a hand with its own older idea.
- **Authority expires**: **30 minutes** (`AUTHORITY_MS`, both ends) after the
  **hand's** last act, and any hand may then take the screen **without a fight**
  — a device's beat does not renew it, which is why the number is the reader's
  and not the row's: the hand's page remembers the last hand row it saw **as an
  age** (the box's `age_ms` carried onto its own clock by `cue.js::age_of` and
  `seen_at`), and a hand's timer dies with its page. What
  expiry changes is not who wins — a later arrival always wins — but **what is
  said**: a hand whose own last word is older than thirty minutes is not told it
  lost the screen, and `held by` is nobody's, so a screen a family left alone
  overnight is simply free in the morning.
  - *Proof without waiting half an hour*: `cue.test.js` moves the **age**, not
    the code — a row stamped at epoch millisecond 1 with `age_ms: 0` is a live
    hold on a page whose clock is fifty-five years ahead of the box's, and a row
    stamped on the reader's own second but served `AUTHORITY_MS` old is nobody's
    (`cue.js::holder_of`, `seen_at`). **No reader subtracts a box stamp from
    `Date.now()`**: the hold's memory is a page-clock instant derived from the
    box's age, so a skewed page neither loses a live hold nor keeps a dead one
    (`common/stores/room_hold.test.js`).
- **Stale screens are dropped for now** (the owner): the picker still lists only
  what is up. A longer directory with "3 min ago" ghosts is a later nicety.

### 7.5 The home: the gear, or a pin

> **Built, 2026-11-24; the pin became the stage's floor on 2026-12-06.** The
> shapes, the verbs and the controls are below; the proofs are §6's `pin`,
> `name-survives-reload`, `home-after-cast` and `release`.

The owner: *"there would also be other kinds of screens, ones that will be pinned
to a certain note (example a tablet on a fridge)"*.

- A screen's `home` is the **gear** by default, or a **pin**: a fridge tablet
  pinned to a note (a shopping list), a frame showing one **picture**, a photo
  frame pinned to a **reel** of them (a slideshow, one every 8 s).
- **The pin is a channel, not a fallback** (the owner, 2026-12-06: *"the
  existence of a pin/idle value should have the same importance as a cast from
  the client and not be treated as just a rotated gear"*). The stage has three
  channels — `idle`, `bed`, `show` — and **the idle is the floor**: it is
  painted first, and a cast is a widget over it (`vidni.js::next_layers`,
  `web/apps/talebox/vidni.js:82`; the store that draws it is
  `web/common/stores/screen.js:1537`, and the gear is its *empty* value). It is
  a pin drawn by the same kind table as a cast (7.3) — the one difference:
  **a pinned reel may loop**, a cast's reel does not (7.3), because a photo
  frame's whole job is to keep going. Said once, and it is the same sentence:
  **a cast ends; a pin does not.** Since §7.3's lifetimes split, neither a
  cast's nor a pin's single picture has a clock — the one is ended by a hand's
  `dismiss`, the other by nothing at all; a pinned reel goes round where a
  cast's stops, and a pinned **film** is cleared when it ends, like any other
  clock that runs out (§7.3's invariant — a lone film has no list to advance
  to, so it is emptied and the screen rests at its gear).
- **A pin of one record is the floor; a pin of a list or a sound is not** (yet).
  A picture, a note or a film pinned is drawn on the **idle** channel and stays
  under every cast (`screen.js:513` `on_floor`). A **list** pin's items are not
  on the wire (§7.9), so the page resolves one and draws it on the **show**
  channel as a cast does, and a **sound** pin is the room's one element (§3), so
  it *is* the bed — both come back when the room empties
  (`screen.js:440-465`), which is the old edge with a new reason: not "the room
  is quiet", but "this pin's drawing lives on a channel a cast took".
- A hand pins it (`pin` intent) — the same reason a hand names it: the screen has
  no input.
- **A cast no longer takes the screen from a floor.** It fades in **over** it
  (2 s) and comes down the same way, and a record pin is still drawn underneath:
  the fridge's list does not have to be drawn again because a hand cast a
  picture, and a cast's end no longer *restores* a home that never left
  (`screen.js:440-465`; `end_show` redraws only a pin whose drawing was on the
  show channel, or a film's element). What a floor does change is the bed's
  **shape**: a screen with an idle value set draws its music as the **strip**
  and the corner's now-playing line, never the fullscreen player — that belongs
  to the empty floor alone (`stage.js:297` `drawn`, the owner 2026-12-06: *"I
  just don't want this pin to be treated as a rotated gear bc that means that
  playing music from a hand will always bring the fullscreen audio player if a
  screen only has an idle value set"*).
- A **pinned film** is the `idle` group, never the `show` group: the device draws
  it on the **idle** channel (the floor — `screen.js:1133` `set_channel`), but it
  states **no `show` clock** for it — a show with neither a record nor a list is
  a show the box refuses (`Show::validate`), and a refusal drops the whole act,
  the screen's own liveness with it (§7.1's body guard;
  `common/stores/room_pin.test.js`).
- `release` puts a screen back to its home on demand; `stop` lands there too
  (7.6), because a stop is a release with the intent "nothing more".

**The wire.** `idle` is one of the row's groups (§7.1), and it is one of exactly
three shapes — a **reference**, never a copy:

| `idle` | what the screen does | how a hand reads it |
|---|---|---|
| `"gear"` | nothing: the gear, the screen's own nothing | `idle: the gear` |
| `{record, kind?}` | one record, drawn by its kind's channel — a note over the bed, a picture full-bleed, a film in its own element | the record's title, resolved where the record lives |
| `{kind, source}` | a list (`reel`, `playlist`, `album`), played item by item — the key its **owner** resolves | the list's title, resolved there too |

`kind` is **a hint, never the truth** (§4: the screen draws by the record's own
probe), and a pinned list is a **key** (`source`) rather than its items: the box
holds no catalogue (§7.2), so a pin is read where the list lives. A pin is also
a **fact of the device**, not the room's present tense: it lives in chunk's
spine beside the name, so a fridge that rebooted — or a box that did — comes
back showing its list (`docs/persistence.md`, "The room's durable facts"). A
hand pins by
writing the group — `{idle: {…}}`, or `{idle: "gear"}` for no pin at all — and a
screen reports it the same way, so the `idle` a hand reads is the one the screen
goes back to. Because `idle` is a group of its own with its own stamp (§7.2), a
`pause` that leaves it off cannot un-pin a screen: an act changes only the groups
it names.

**Where a hand presses it.** Two presses, both in the picker (§7.10.1's freeze
binds the **machine and the home**, and neither grows a control — §7.12's
"one question, not two" is untouched):

- **Pin** — on a screen's row in the picker's list, and it was rewritten on
  2026-12-05 (the owner: *"the pin specifically doesn't seem like it works at
  all. All I see is always pin to gear (even if music is playing or an image is
  being shown)"*). It used to pin what **the hand** was holding — a nomination,
  the queue's reel, the shell's element — and an attached hand holds nothing by
  definition (§7.2: its body moved or `attach` paused it), so every row in the
  room read `Pin to the gear`. The press is the **screen's** truth now:
  `ScreensPanel::pin_of` is *what it is showing right now*, as the `idle` group's
  own shapes — a show's record, a show's list (a reel), else the bed's list key or
  its lone record — and the row says where the screen rests today (`rests on: the
  gear` / `a picture`, `cue_read.js::home_of` through `rest_of`). **The gear is a
  second, explicit press**, drawn only where the screen does not already rest
  there: never the silent fallback for an empty hand, and never the answer a
  screen holding nothing gets. A `home` stays a record **or** a list (§7.5's
  three shapes; a list keeps its key and its kind). A pin **takes** the screen (it
  is an act, §7.4) and casts nothing, and it **is not a move**: nothing is claimed
  and nothing attached — the class of the `present` claim deleted in `ea89ee0d`.
- **Empty it** — on the screen's own row, beside *Let go* and *Take it with me*.
  One `release` cue: whatever is cast comes off and the screen lands on its home,
  and the attachment stands — letting go is its own press (§7.13).

**What the screen does with it**, in the places the difference lives: it
**draws** the home exactly as a cast is drawn (`draw_truth`, the same kind table)
— a pin of one record on the **idle** channel, where it is the floor and stays
under every cast (`screen.js:1537`), and a list pin's item on the show channel
until the room empties (`screen.js:440-465`) — and it reads §7.5's flag at two
seams — `stage.js::hold_of(kind, at, {reel, pin})` (a pinned record that is not
in a reel has **no end**) and `stage.js::after_of(session, {pin})` (a pinned
reel's last item is followed by its first; a cast's is followed by nothing).
`screens.js` asks with the home's own flag, which is why **a cast's reel still
does not loop**: the flag is not a mode, it is "what is on the screen is the
home".

**A pin is not a cast, and a cast is not a pin.** Four consequences worth the
words:

- **A hand's `dismiss` cannot take a pin down** — a dismiss takes down what a
  hand put up, and the home is nobody's cast. A screen comes *off* its pin by
  being **pinned to the gear** (one press, and the home is the gear again); a
  **cast** comes off by being released.
- **A release on a screen already showing its own pin is not a change**: no
  flicker, and a pinned reel keeps its place rather than starting over.
- **A cast's end no longer *redraws* a record pin** — it never left the floor
  (`screen.js:440-465`); what it redraws is a pin whose drawing lives on the
  show channel (a list's item) or a film's own element, which the cast film held
  while it was up. That is also why a pin's own reel restarts from its first
  picture after a cast: a list pin's item is a show-channel drawing, and a home
  is where a screen goes.
- **A pin's note is live, as a cast's is** — `watch_notes` subscribes to whichever
  channel holds a note and the write after an edit names that channel
  (`screen.js:1313` `watch_note`), so someone typing in a fridge's shopping list
  updates it on the wall exactly where a cast's note would. A note drawn and not
  watched would freeze at the moment it was edited.

### 7.6 Expiry and failure

> **Built, 2026-11-25, in the state model's words (§7.1).** The numbers and the
> rules are below; the proofs are §6's `stale-cue` and `error`, and the box's own
> cells are `db/cue.rs`'s `a_row_older_than_two_minutes_is_no_state_to_adopt`,
> `a_stale_row_drops_out_but_is_still_there` and
> `the_echoes_error_is_a_closed_word_and_a_clear_is_a_clear`.

**The two promises, in one table.** A screen must not draw something nobody asked
for *now*, and when it cannot draw what it was given it must say **why** — not
crash, and not sit mute.

| what | judged where, against what clock | the boundary | what the person sees |
|---|---|---|---|
| **a row is too old to be the room** | **the screen**, at adopt-time, by its **age**: the box's `age_ms` (`now − row.at`, measured on the box's one clock and served with the row) plus the time this page has held it (`cue.js::age_of`, `stale`). The box holds the same law and the same edge (`db/cue.rs::CUE_STALE_MS`, `Stage::stale`, `Cues::fresh`) | exactly **2 minutes** old is stale; 2 min − 1 ms is not | the room is its **idle** — the gear, or the pin — and nothing starts. Nothing is written on anyone's behalf |
| **a record that will not play** | **the screen**, at the two places a record can fail: the facts door (`screen.js::truth_of`) and the element itself (`@stores/sound`'s `error`, the presentation video's `error` event) | a closed set of **two words**: `media` (the element refused the body — a `404`, a codec, a truncated file) and `unknown` (the box has no such record) | the strip says `won't play: …`, the stage draws the record's id and one sentence (never an element, §4), and after **4 s** the room fades to its idle. The word **stays** on the row until the next thing plays |

- **A row older than 2 minutes is not the room.** A screen that wakes takes its
  **idle** rather than drawing a ten-minute-old film to an empty room. The window
  is **`CUE_STALE_MS` = 2 minutes**: long enough that a cast a rebooting screen
  (or a socket that dropped on blur, §2) missed *this minute* is still the
  room's, short enough that nobody comes home to a film they did not start this
  hour.

  **Why the screen judges, and not the box at delivery.** The screen is the only
  end at the only moment the room is drawn. The box **does not drop a row the
  moment it goes stale**: it keeps it for a while past the window, so a reader
  may still re-read it — the screen is what decides not to draw it. Authority is
  the hand's own page (§7.4), so there is no hold on this row to preserve;
  dropping it early would only make a woken screen's re-read cheaper.

  **Telling a redelivered act from a fresh one is not this rule's job any more.**
  There is nothing to execute twice: an act is state (§7.2), so a resubscribe, a
  focus re-read or a reconnect re-reads a row and changes nothing. The staleness
  rule only decides whether the row that stands is still the room.

  **Age, not skew.** The rule is an **age** and never a difference of clocks:
  the box computes `age_ms` (its own clock minus the row's `at` — one machine,
  one subtraction) and hands it over; the page adds the milliseconds it has held
  the row since it heard it (`heard_at`), and that sum is what `stale` and
  `up`/`STAGE_FRESH_MS` judge. A reader's clock is never compared with a
  writer's, so a screen whose clock is an hour out is drawn, listed and beaten on
  exactly the same terms as one that is right — its row is as old as the box
  says it is. The cost of that honesty is that a wrong clock can no longer be
  *shamed*: there is no refusal to quote.

  **The box used to compare, and does not any more.** A write whose `at` was
  more than `CUE_STALE_MS` from the box's clock was refused on either side
  (`db/cue.rs::clock_skew`, "3600 s ahead of the box" / "3600 s behind it"),
  because a group's merge clock only ever moved forward: a row from the future
  could never be superseded and a device an hour fast froze its own row, while a
  clock an hour slow made a screen that never appeared in a picker. The
  one-clock pass removed both the comparison and the freeze — the box stamps
  every group with its own clock on arrival (§7.2), so a skewed writer's act
  lands like any other and its row ages as the box measures it. The writer's own
  clock survives in one field only, `sampled_at`, where it is the element's own
  anchor for `position`: a **measurement**, which nothing can check against
  anything, and the one place a second must come from the device because only
  the device has an element. A **pose** ask is still ordered by the hands' own
  clocks (`Pose::later_than`), which is a social rule between people in one
  room, and not a machine's state.

- **What a waking screen does with a stale row: nothing, and then its idle.** The
  row is **not the room**, so it is not drawn and nothing is written back — there
  is no `refused` word for a screen to write into anyone's row, and a screen
  answering a hand it was not asked by is not a thing the wire has any more. A
  page that has drawn nothing yet (a boot) draws its **idle** — the gear, or the
  pin the fridge lives on — and says so at `debug`. A page that *has* drawn
  something does **nothing at all** to a stale row, which is what keeps an old
  row from taking down a cast that is running now.

- **A record that will not play writes `error` on the device's own row** — a
  refusal's **name**, not a stack, and not a reply to anybody. The device does
  not apply what it cannot draw; it says why in one word on the row a hand is
  already drawing, and fades its own room to its idle after a beat. The set is
  closed at both ends (`db/cue.rs::ERRORS`, `cue.js::ERRORS`) and the box refuses
  an act carrying any other word, so a strip can never print a JavaScript stack:

  | word | what it means | where the tree already says it |
  |---|---|---|
  | `media` | the element refused the body — a `404`, a codec this browser lacks, a truncated file | `@stores/sound`'s `refuse_element` |
  | `unknown` | the box has no such record: the facts door refused, or the note is not here (an unreachable box's facts door lands here too — "the box would not say" is the same word, and a room whose box is away has bigger news than its strip) | `truth_of`'s own word; `utils/media.js::kind_of`'s for a record nothing can read |

  **`autoplay` is deliberately not one**, though `sound.js` speaks it: the
  browser's play policy refuses a *gesture*, not a body. The screen draws that
  record honestly — the cover or the poster, paused, with the Play the hand
  needs — and fading it home after a beat would take away exactly the control
  that makes it playable.

  **Who writes it.** The device, and only the device, as one more act on its own
  row: `{at, by, error: "media"}` — the same write a beat is. **The room holds it
  4 s** (`stage.js::ERROR_MS`): the refusal is a *change*, written and pinged at
  once, so a hand's strip reads it before the room moves however slow the sampled
  beat is — and four is half an image's 8 s hold because a refusal is **news**,
  not content; the room must not be held hostage by a card that says nothing
  plays.
  **Cleared when the next thing plays** — the device writes `error: ""` with the
  act that starts the next record — and by nothing else: a stop, a release or a
  pin leaves the word on the row, because it is *why* the room went home and the
  hand is owed the sentence until it asks for something else. **An older act
  cannot resurrect it**: `error` is a group like any other (§7.2), so a late
  sample of a row that said `media` loses to the clearing. **The hand's sentence
  stays readable** after the fade: `cue.js::error_said_of` writes it, and it
  stands on the rows a hand already reads — the bar's words
  (`Screens.svelte:136`) and the card's row (`ScreensPanel.svelte:393`) beside
  `over_said` (`won't play: the box has no such record`).

  **One thing deliberately outside it**: a **pin** whose own record will not play
  writes no `error` and fades nowhere — the pin is the idle, and "fade home"
  would be a loop. Its sentence *is* the room (§4's id and one sentence), which
  is what a broken pin deserves; a hand changes it by pinning something else.

- A **stop** empties the bed (`{bed: {…, playing: false, position: 0}}`), so
  nothing is ever left on a screen nobody asked for — and the screen lands on its
  **idle** rather than on a blank gear: a hand that stops a song on the fridge's
  tablet finds the shopping list again, not a blank darkroom.

### 7.7 The slices

1. **A — the backbone. Built.** One row, the room's state, and a hand's bar
   showing the screen's clock (`Kitchen · 2:41 / 4:12 · playing`). Drift
   correction is the one piece of A's sentence left to B: the row is here, the
   bed act that corrects it is B's. *Proof:* one row on the box; a hand reads a
   position it did not write; a reloaded screen re-says what it is doing; the
   pixel lane draws the row (`echo`, §6).
2. **B — the session follows the hand. Built**, including **the owner's
   correction of 2026-11-21 as B's follow-up** (also built): `load`/`play`/
   `pause`/`skip`/`seek`, index follow, **attach / detach / take it with me** —
   the "also play here" mirror is gone, and a start while attached is a `load`,
   never a play in the palm — and the drift correction A left here. *Proof:*
   a hand's skip moves the screen's item; the hand's bar and the screen agree to
   1.5 s (`session`, `skip`, `paused`, `drift`, `named`, and the follow-up's
   `attached`, `one-off`, `detach`, `reattach`, `take`, §6).
3. **C — the two-channel stage. Built.** Notes and images over a playing bed,
   video exclusive, the 8 s hold, the hairline transport, the 2 s fade between
   items; rilti's queue castable as a reel. The rules are `apps/talebox/stage.js`
   (pure, one cell each), the store `@stores/screens` (`showing$` is the two
   channels and `present$` the video's own clock), the pixels `Vidni.svelte`, and
   the verbs `present`/`dismiss` with the stage row's `present` field (§2).
   *Proof:* `present-note` (the bed's clock moves under the words, the hairline
   42 px against the cover's 140), `note-skip` (a bed skip leaves the note),
   `dismiss` (the fade down and the bed's place untouched), `present-image`
   (full-bleed, held 8.0 s), `present-video` (the bed paused, then resumed where
   it was), `reel` (a session of pictures and a track, item by item) — §6.
4. **D — names, pins, takeover. Built** (2026-11-24). The name prompt on first
   cast, the whisper on the gear, `pin` and `release` (the closed list's twelfth
   and thirteenth words), a screen's `home` drawn on the channel it belongs to
   (a record pin is the **idle** floor, §7.5; a list pin's item is the show's),
   authority, its **expiry** and the loser's sentence. The rules are
   `apps/talebox/stage.js::hold_of`/`after_of` (the one difference: a pin does
   not end) and `cue.js::home_of`/`held_by`/`contested`; the store is
   `@stores/screens`' `home`; the verbs are `db/cue.rs`'s `pin`/`release` with
   `Home`. *Proof:* `pin`, `name-survives-reload`, `home-after-cast`, `release`
   (§6) — a screen pinned to a picture and coming back to it, a name that outlives
   the screen's own reload, a cast's end that lands on the home, and a second
   hand told *held by <who>* before it takes the screen with one press.
5. **E — expiry and errors. Built** (2026-11-25). The **2-minute** rule (a cue
   that old is not a cue, judged on the screen at obey-time), the stage row's
   **`error`** as a closed two-word vocabulary (`media`, `unknown`), the hand's
   sentence on the strip, and the **4 s** fade home. The rules are
   `apps/talebox/cue.js::stale`/`error_said_of`/`ERRORS`, `apps/talebox/stage.js`'s
   `ERROR_MS`, and `db/cue.rs::Stage::stale`/`Cues::fresh` on the box's side; the
   store is `@stores/screens`'s obey guard and its error path. *Proof:*
   `stale-cue` (an old row is not obeyed — before and after a waking screen) and
   `error` (a record that will not play says why and the room fades home), §6.
6. **G — onboarding a screen. Built** (2026-11-25, §7.9): a screen with no
   session shows a code and a hand approves it — **the *login* road that needs no
   keyboard; the *address* road is still open and is discovery's** (§7.9). The
   doors are `slepau/auth/src/ends/pair.rs` (mint, facts,
   approve, collect, and *Forget this screen*), the rules `src/pair.rs`, the
   pose `apps/talebox/Pair.svelte`, the hand's field on the family page
   (`apps/auth/Federation.svelte`, §7.9). The
   **address** step is discovery (§7.9.1, built the same day): a box answers
   one UDP probe with its family's name, its root key, its LAN addresses and
   its port (`slepau/talebox/src/discover.rs`), and the app's first-run page
   draws what answered, so a television picks its box instead of pasting a
   link. *Proof:* `pairing`, `reroll`, `expired`, `wrong-code`, `paired`,
   `forgotten` (§6) — a fresh screen pairs by code end to end, a wrong and an
   expired code are refused in sentences, the collected session is a login's,
   and Forget puts the screen back at the pose — and discovery's own cells
   (§7.9.1): a probe gets an answer, a stranger's datagram gets silence, and
   the page draws a found box, nothing found, and a host that cannot ask.
7. **F — local when we can** (7.8), **last and optional**: a LAN listener and
   mDNS on the app, `stage.lan` in the row, try-local-then-relay in the hand.
   *Proof:* two devices on one network exchange a cue with the family box
   stopped. "Not yet" costs nothing; A–E and G do not depend on it.

**The order is A → B → C → D → G → E → F**, and it is the order because each
slice is the next one's floor: the row needs its act; following the hand needs
the row; the two-channel stage needs a bed to keep playing under; names,
pins and takeover need a stage to describe; **a screen has to be in the family
before any of it is asked of it, and a television cannot type** (G); expiry needs
a session to expire, and an error needs a stage to refuse on; local needs the
wire shape all of the others settled.

### 7.8 The transport: local when we can, the box as the backstop

The owner asked whether a hand and a screen should not simply find each other on
the local network (*"you would want to change what's being shown somewhere when
it's right in front of you"*), and then found the wall himself: **a browser page
cannot listen.**

- **The messages are the transport's, not the box's.** 7.1's `cue`/`stage` shapes
  are the wire protocol. The box is its first implementation; a LAN socket is
  the second, and it speaks the same rows.
- **The box carries the address, not the bytes.** A screen that can listen (the
  app) publishes `stage.lan: {addr, port}` beside its name; a hand — native **or
  browser** — tries that address first, because a page can dial a LAN host even
  though it can neither discover nor listen.
- **Discovery**: mDNS on the app (`_talebox-stage._tcp`); a browser hand uses the
  box's directory to learn the address. Family keys are the trust: the screen
  challenges, the member signs, and a stranger on the same WiFi fails. No pairing
  code, nothing typed on a television.
- **What cannot be local, ever**: a **browser** screen — a tab cannot listen, so
  it is driven through the box (WebRTC would be the only road, and is not
taken). The app is the screen, which is the owner's answer: the fridge tablet
  would run the app, and a web tab on a TV is a convenience.
- **Media stays where the bytes are.** Local control does not move bytes; the
  record still comes from the family box or the screen's cache.
- **Order**: this is slice **F**, last, and "not yet" costs nothing. It is an
  optimisation (no round-trip per skip, and an echo four times a second), not a
  part of the model.

### 7.9 Onboarding a screen — a code, and a hand that approves

The owner, 2026-11-21: *"when I install the app on the google tv how exactly am I
to log in … I'm gonna be hit with a paste the link which is almost impossible
through a remote … we didn't think about this did we"*. We had not: every design
above assumes the device already has a session, and the family's usual road is
pasting an invite link — impossible on a television.

**The screen shows a code; a hand approves. Zero input on the screen.**

1. A device with **no session and no touchscreen** boots into the **pairing
   pose**: it mints its own keypair, writes `pair/{code}` with the box, and draws
   **six characters, big, plus a QR** (the QR carries the code and the box's
   origin). That is the whole screen.
2. A hand already in the family opens **the family page's *Pair a screen***
   (`/app/auth/fed`, `apps/auth/Federation.svelte`) — the one-time acts live
   together, beside the invite link and the roster — types the six characters (or
   scans the QR), and approves. The approval is the hand's **signature** over
   `{device_pub, name?, at}` under its member key, and the box enrols the device
   through the path auth already has (`slepau/auth/src/device.rs::enroll`).
3. The screen lands in the screen pose (`auto` → no touchscreen → screen), unnamed
   until a hand names it (7.4), and is an ordinary screen in the picker.

**The rules that make it safe.** The code is single-use, **60 s**, six characters
from an unambiguous alphabet; approval can only come from a family member, so
someone who reads the code off the wall cannot approve themselves; the enrolment
is bound to the **screen's own public key**, so a stolen code cannot be replayed
on another device; the door is rate-limited like `/auth/fed`; and **Forget**
revokes it (auth's existing revocation) — pressed on the **roster row** of the
screen the approving hand admitted.

**The roster is the hand's own record of what it admitted** (`apps/auth/roster.js`,
`talebox:screens` in the page's storage, capped at 32 rows): the screen's name,
its key's short form (the address every cue row names), when it was admitted, and
*Forget*. It is the hand's because no auth door lists a member's devices — the
box knows the enrolment it made, not which hand made it — so a family's other
hands see their own rows, and the box's `/auth/user/device/forget` is what
actually revokes. Moving pairing here also moved the six-character field **out of
`#chrome`**: it is an island's field now, reached by the pointer the ordinary way
(§7.13).

**Not a television-only road.** Pairing by code is how *any* device that cannot
type joins — a headless box, a wall tablet, a browser tab on a TV — and once 7.8
lands the same exchange can happen entirely on the LAN, though it never needs to.

**What this solves, and what it does not.** It removes the **login** step and
nothing else. The **address** step is still a link: a browser tab on a television
needs none, because the page was served by the box and `location.origin` *is* the
box; the app is `tauri://localhost` and reaches the family's boxes through the
core's own family record (`app/src-tauri/src/core/family.rs` — a typed key, an
invite blob, the box's pair link, or a per-family build). **A fresh install that
knows no family has no address, so the pairing pose has nothing to mint
against** — the owner's finding of 2026-11-25: six characters are no use to a
television that cannot find the house. The missing piece is **discovery**, not
authentication — §7.9.1 answers it. The proof is honest about its own reach:
the lane's screen was **served by the box**, so every checkpoint held the address
it never had to find.

**Discovery, and why the code can go once it exists (§7.9.1).**
mDNS on the box plus a nearby list on the pairing pose answers the address
without a keyboard. It does **not** answer admission — a stranger's phone on the
same WiFi discovers the box too — so the code's second job survives; but its
*shape* does not have to. The code exists only because the **hand initiates**: it
types the code into its own surface, so the hand must be told which screen it is
approving. Turn it round and the code disappears: the screen asks, the **box**
asks the family (the notices road, `push.rs`), and a hand presses *yes* against
the device key the request arrived with — no reading across a room, no 60 s race,
and the binding is the request rather than a string a person carried. What stays
is the pending map, the key binding, enrolment and *Forget this screen*; what
goes is the code, the QR and the public half of the five doors. One fallback
stays — the code, for a network that drops multicast or a house with no hand on
it that evening. Open admission stays closed: no hand, no join.

**Built, 2026-11-25.** Five doors, and each is the smallest shape that can carry
its fact (`slepau/auth/src/ends/pair.rs`):

| door | who may knock | what it carries |
|---|---|---|
| `POST /auth/pair` | **public**, limited with `/login` | `{device_pub, name?}` → `{code, handle, expires}` |
| `GET /auth/pair/{code}` | a member | the row a hand is about to sign: `{code, device_pub, name, expires}` |
| `POST /auth/pair/{code}/approve` | a member, from a key enrolled to them | `{at, by, sig}` → `{code, user, name}` |
| `POST /auth/pair/{code}/collect` | **public**, a poll's limiter (1/s, burst 60) | `{handle}` → `202 {pending}`, or `200 {token, user, code}` and the `Set-Cookie` a login writes |
| `POST /auth/user/device/forget` | the member whose device it is (or an admin) | `{device}` → the key leaves the roster |

- **The pending map is the box's, not a table.** `src/pair.rs` holds
thirty-two rows in memory, each 60 s and single-use, and a restart forgets
every code it did not collect — nothing a reboot revived could still be
approved, and the row needs no spine op to say so.
- **The alphabet is the room's.** Six characters from twenty consonants
(`BCDFGHJKLMNPQRSTVWXZ`): no vowels, no `I`/`O`/`0`/`1`, so a code read from a
sofa is a code typed correctly.
- **The approval signs the row, not the request.** The payload is
`talebox-pair-v1\n{device_pub}\n{name}\n{at}` built from the pending row, and
the signer's key must be enrolled to the same member that holds the session
(`device::user_of`) — a stranger who reads the wall can approve only as
themselves and only with their own device. The screen's key then enrols under
that member (`db.enroll_device`, the path auth already had) and a **member-role
session** is minted carrying the screen's key as a `device` claim. That claim is
the one thing a screen has that a phone does not: `session::resolve` refuses a
token whose device is no longer enrolled, so *Forget this screen* ends one
screen on every slepau at once and leaves the hand that pressed it signed in.
- **The screen collects exactly once.** The handle is 32 random bytes and is
never drawn; the token waits on the row from the approval until the collect, and
a second collect of the same code is `403`. A screen that loses its window asks
for a new code, which is what `Pair.svelte` does when its 60 s runs out.
- **Witnesses.** `src/pair.rs`'s eleven cells (the alphabet, normalise, the
60 s edge, single use, handle-only collect, the 32-row bound, an expired code
still answering expiry after the screen re-minted, the unknown code's sentence,
the payload); `ends/pair/tests.rs`'s twelve (mint → collect → the session
resolves, the pending `202`, members-only own-enrolled signature, a stolen code
replayed onto another key, expiry and no collect after it, an unknown code as a
plain `403`, a stale `at`, the mint's `429`, Forget killing the screen's session
but not the hand's, who may forget a screen, the `device` claim on the paired
token, single-use approval); `serve.rs`'s ladder lists the four doors at their
rungs; `pair.test.js` (eight cells) and `keys.test.js` (three) hold the page's
half without a browser (the alphabet, the TTL edges, the QR's string, the signed
bytes byte for byte, the device name's cross-language vector, and real Ed25519
sign/verify through `crypto.subtle`).
- **What is not built.** The QR is `${origin}/app?pair=CODE`, a link a phone's
  camera opens into the hand's field, not a scanner the page runs; the name a
  screen suggests is signed and shown to the approving hand, but the stage's
  name stays §7.4's (a hand gives it); and a screen's key lives in `localStorage`
  beside the pose's word, so clearing the app's data is a new screen identity —
  it must be paired again, not a lost account.

### 7.9.1 Discovery — a television finds the box by itself

**What this solves, and what it does not.** Pairing by code removed the
**login** step for a device with no keyboard. It did not remove the
**address** step: a browser tab on a television gets the address free because
the page was served by the box, so `location.origin` *is* the box — but a
**fresh install that knows no family has no address, and the pairing pose has
nothing to mint against.** That is what discovery is for, and that is all it is
for: it answers *who is in this house*, and the code above still decides who
may join.

**Built, 2026-11-25 — the cheapest road, and why it is not mDNS.** The obvious
answer is mDNS, and there is a trap in it on the one device this is for:
**Android drops multicast traffic without a `WifiManager.MulticastLock`**, so a
Rust mDNS browser (`mdns-sd`) receives nothing on a Google TV unless we also add
a JNI multicast-lock call — a dependency *and* a platform binding *and* a
permission. A **broadcast probe with a unicast reply** has none of those: a
broadcast send is allowed, and the box answers **straight back to the socket
that asked**, so no multicast reception is ever needed. It is also less code
than an mDNS responder plus browser, and it added no dependency at all.

**The wire, exactly.** One datagram, versioned twice — in the probe's bytes and
in the reply's `talebox` field:

| | |
|---|---|
| probe | UDP to port **47823** — the ASCII bytes `TALEBOX-DISCOVER 1` (18 bytes, nothing else is a question) |
| answer | one JSON datagram, unicast, to the sender's own port |
| when | **on demand**: the app asks; nothing listens forever and nothing dials a stranger |

The reply, in full — four facts and a version, all of them already public in
the record (`GET /fed/doc`) and in the directory (`/f/<key>`):

```
{"talebox":1,"root":"<64 lowercase hex>","name":"losab_badub",
 "at":["http://192.168.1.10:4000"],"port":4000}
```

- `root` is the family's public key in hex — the same string a paste carries.
- `name` is the family's spoken name, `client::record::family_name`, derived
  from the key and re-derived by the asker (display only; a box that sends none
  is drawn as *the box at <host>* rather than as a blank line).
- `at` is where this box may be dialled **on this network** — the record's own
  `at` entry filtered to private/link-local/loopback addresses, with **the
  address the asker's own route reaches it at** put first (a wildcard-bound
  listener cannot otherwise learn which of its addresses a peer can dial).
- `port` is the front door's, so a caller holding one address can build
  another.

**Silence is the rule for everything else.** A malformed, oversized or foreign
datagram gets **no answer** — never a diagnostic, which would be free
amplification and a battery drain a stranger's port scan pays for. One datagram
in, one out, no state: the answer is built from the record read *now*, so an
epoch flip changes the address list the next answer carries, and the box keeps
no table of who asked.

**One spelling, two halves.** The vocabulary is `client::discover` — the crate
the box (`slepau/talebox/src/discover.rs`) and the app
(`app/src-tauri/src/core/discover.rs`) both link — so the probe and the reply
cannot be spelled two ways. The port is `TALEBOX_DISCOVER_PORT` (plumbing, like
every `*_SOCKET`), because a lane and a second box on one machine move it; only
the *listener's* port is fixed, since the reply goes back to the sender's own.

**Announcing is a knob, and it is on.** `network.discover`
(`config/knobs.toml`, group *On the network*), `true` on a fresh box — the
owner, 2026-11-25: *"yes announce by default"* — because a television that
cannot find the house is the bug this exists to end. Off is the keeper's
opt-out for a box whose family name must not be readable on the wifi, and off
means the socket is **never bound**: not a box that answers slowly.

**What announcing costs, plainly.** A stranger on the same wifi — anyone who
sends one datagram to one port — learns this family's **name**, its **root key**
and a **LAN address** of this box. That is everything, and it is the same
triple a WiFi scan and one ping teach them. **What they cannot do**: join. There
is no credential in the reply, no secret, no door it opens — admission is still
the six-character code (60 s, single-use, bound to the screen's own key) and the
signature of a hand already in the family. An unattended admission is the one
door that stays shut: **no hand, no join.**

**Where each half lives.** The box answers from its own binary
(`discover::spawn`, spawned in `slepau/talebox/src/serve.rs` beside the
directory publisher, after the record exists and never awaited); the app asks
with `nearby()` — the core's `core::discover`, exposed as `commands::nearby`
beside `family_get`/`families`/`family_switch` and as the bridge's `nearby()`:
one probe to the broadcast address **and to loopback** (a box and the app on
one machine is what a lane is, and a broadcast does not always come back to the
sender), answers collected for **1.2 s**, deduped, an address-less answer
dropped, a name-less box named honestly.

**The screen.** The address step is the app's **first-run page**
(`app/src/index.html` + `app/src/shell.js`), because that is where a fresh
install actually lands: `family_get` answers no family → *Which Talebox is
yours?* — and that page's paste field is exactly the step that is impossible
with a remote.  It gains **"Boxes in this house"** above the form: one
native `<button>` per box — the family's name and the host — so the platform's
own focus walk *is* the D-pad (arrows move, Enter picks; the ring is
`shell.css`'s, already drawn for a television). Picking one is the same act as
pasting: `family_set` with the invite blob `{root, at}`, and the pairing pose
draws its code against that box. **With nothing found** it says so in one
sentence and the paste field is still there, unchanged — the paste is the
*fallback*, not the road. **`Pair.svelte` is deliberately not the place**: a
screen reaches the pairing pose only when it is *in* a family and has lost its
session (`Forget this screen`), so it always has an address; a fresh install
has none until its first-run page has found one.

**Which page the pick lands on is the pose's, not the form's** (2026-11-29, the
owner's television: discovery worked, the box was picked, and the app asked a
remote to type a password — no code, no darkroom). The first-run page already
asks `shell_state`, which answers `pose` (`app/src-tauri/src/commands.rs:841`);
it was answering and nobody read it. A family set and no session is two roads:
a **hand** keeps the Svelte login app (`/login`, the only page with
Register/Reset), and a **screen** is handed to `/app`, where the very next frame
is the pairing pose (`web/apps/talebox/Shell.svelte:475`). A television has no
keyboard, so the login form is one device's page and not the other's
(`app/src/shell.js`'s login step).

**A browser tab cannot discover** and the docs say so where a person will read
it: JavaScript cannot send UDP, so a tab has no `nearby()` seam, draws no list,
and the paste is the browser television's road — which is why the block is
*hidden* rather than empty on a host without the seam.

**Proof.** `slepau/talebox/src/discover.rs`'s five cells — a probe on loopback
gets the family's name, the root key and a LAN address; a malformed, empty and
oversized datagram gets silence **and the next probe is still answered**; the
knob is on by default, off turns it off, and with it off `spawn` binds nothing;
a family with no record answers nothing; only this network's addresses ride and
the peer's own road comes first. `client::discover`'s four — the reply round
trips and carries nothing secret, only the exact probe is a question, a
stranger's datagram is never a reply, and only a private address is "on this
network". `app/src-tauri/src/core/discover.rs`'s three — the same box answering
twice is one row, an address-less answer is dropped, a name-less box is named
by where it is. `app/src/nearby.test.js`'s five — the first-run page, over a
fake document and a faked `nearby()`: a box drawn as one row (native button,
name and host), a pick that is a `family_set` with the blob, **nothing found** as
a sentence with the paste field still working, a host with no seam drawing no
list, and the static page carrying the block hidden. The hand-over the pick
lands on is `app/src/shell.test.js`'s cell: a family set and no session leaves
for `/app` when the pose is `screen` and for `/login` when it is a hand.
**What no lane can do**:
headless Chromium cannot send UDP, and a native cell is the honest ceiling
here — **the real television is the owner's check**, and it is owed.

**What is not built.** The turn-round the paragraph above this one describes —
a box that asks a *hand* to admit a screen it heard on the LAN, so a join needs
nothing typed anywhere — is not built and is not this. LAN pairing (§7.8's last
paragraph, slice F) is still not built. And discovery says nothing about
*whose* boxes are on a network: a family with two boxes answers twice, and the
list is a list of boxes, not a claim that any of them is yours.

**One question this slice could not decide for the owner.** *Forget this
screen* removes the screen's **key** from the member's record: the screen is
nobody at its next request (the lane proves it lands back on the pairing pose),
and a hand may pair it again with a new code. It is not a standing ban — the
same physical device can be re-admitted by the family, which is the same power
that admitted it. If "forget" is meant to mean *this television is never a
screen of ours again until an admin clears it*, that is a second fact (a
refused key) and a second door; it is not built, and the question is the
owner's.

### 7.10 The way out — a screen can become a hand again

> **Built, 2026-11-22; the hand's road removed 2026-11-30** (the owner's finding,
> 2026-11-21). The road below is in the tree: the hold and its sheet on the
> screen (`Vidni.svelte`, `apps/talebox/hold.js`), whose press writes the
> device's own word (`@stores/pose::turn`). **A hand cannot pose a device**
> (§1): the picker's *Switch to hand* is gone, `pose/{device}` is written only by
> the device, and the box refuses a write naming any other author
> (`slepau/chunk/src/db/cue.rs::Cues::pose_apply`). The pixel lane's `pose-hold`
> and `pose-idle` checkpoints prove the hold, and its red proof was run (§6).
> **What a remote's OK means** since 2026-11-30: a *short* press is the
> transport's play/pause (§1), and only a **held** one is this way out.
>
> *Forget* was G's and is now built there (§7.9): the family page's roster row
> carries it beside the screen's name and key, and the screen drops back to
> pairing at its next request. What was built is a 2000 ms hold with a 12 px
> drift budget, Enter/Space as the remote's OK, a 10 s idle dismissal, and a
> browser's sheet taking the load its kept word waits for.

The owner, 2026-11-21: *"big flaw for devices that could optionally be made
screens — how exactly is screen mode turned off?"* Found in the code: in the pose
`#island` is `display: none` and `#chrome` answers only the stage's transport, and
the one control that writes the pose word is the **account page**, which is an
island. So an optional screen is a one-way door: a tablet set to `screen` has no
way back short of clearing the app's data.

**Two ways out, cheapest first — and both are the device's own.**

1. **On the device — hold the stage.** A press-and-hold anywhere on the stage for
   ~2 s (a finger, or a television remote's OK) opens one small sheet: *This
   device is a screen · Switch to hand*. Choosing it writes the pose word (a
   device fact, `@stores/pose::turn`) and comes back into the shell. It works when
   idle (the gear is the only thing there) and while something plays (hold on the
   cover). A **hold**, not a tap, so a sleeve cannot change the mode, and the
   sheet is a second deliberate press. **A short OK is not this**: it is the
   room's play/pause (§1, 2026-11-30), read at `keyup` — the hold is what makes
   the same key the way out.
2. **Forget** — revocation (7.9): pressed on the screen's row in the family
   page's roster, it drops the device back to pairing, which is how it stops
   being a screen at all.

**Why not from a hand.** It was a second road, and it broke the pose's one
owner: a hand writes the *other* device's row, so a `hand` ask outlived the
person's word and every load obeyed the ghost (the owner: *"making a browser tab
a screen doesn't stick? a reload briefly makes it a screen and then it comes back
as a hand"*). **A hand cannot change another device's pose** (§1): the picker's
*Switch to hand* is deleted, the box refuses a foreign author, and a television
you cannot reach is changed by its own remote — the hold's Enter/Space — or by
its own account page if it can draw one. `pose/{device}` is the device's own
word on the box (a browser's has no `device.json`), and its own surfaces are the
only ones that read it.

**What this is not.** Not a settings row on the screen itself (a screen is touch
and go), and not a browser-only path: the hold works in a tab exactly as it does
in the app, which is what closes the browser's own one-way door.

### 7.10.1 The cast surface — the decisions (2026-11-21)

The owner, holding up the built panel: ten buttons in a column, a name field that
fights its own echo, and *"the crowding of buttons is because of our inability to
properly make the whole thing just more intuitive and better integrated into
Talebox's UX"*. He is right: five slices each **added** a verb and none removed
one. These are the decisions, and each one is mostly a deletion.

1. **The cast is the pill.** While a hand is attached, the shell's one sound pill
   *is* the screen's: its clock in the clock slot, `on Kitchen · Boys Boys Boys`
   in the faint line under the wave, and the **one** transport a session has
   beyond play — a skip. Play/pause and the wave act on the screen, because the
   pill acts on what is playing. No second player, no second strip. *(Deletes the
   panel's Pause and Skip rows.)*
2. **The card is behind the sound slot.** A press on the pill anywhere but the
   wave and the play button opens one card, and a second press puts it away: the
   screen's echo (`@stores/bar`), the one press for the record the hand holds,
   and **one `⋯`**. *(Deletes "Play this", "Another screen…" as rows, and the
   name field + Name button — a name is asked once, by a prompt, §7.4.)*
3. **The `⋯` holds exactly four things** — `Detach`/`Attach`, Take it with me,
   Release to its home, Another screen…. Nothing may be added to it without
   removing one. *(Superseded, 2026-11-28: the disclosure is gone — three acts
   stand inline and the fourth was a question the room's own list answers,
   §7.13's row 3.)*
4. **`Present` and `Dismiss` move to the item.** Showing a note or a picture is
   the *item's* own cast control — the same act a sound already has — and "take
   it down" is that control pressed again. A panel may not offer to present
   something the person never chose. *(Deletes both rows.)*

   **Superseded, 2026-11-26 — the corner act, and then the page's own press.**
   The item's cast control turned first into a *button on every item*: a
   *Present on…* on the note page, in kurji's viewer, beside every sound in a
   note's body — a dozen little buttons, each answering a question a person had
   already answered by opening the record. The owner's answer was one act that
   knows what the person is looking at: *"Couldn't the corner icon itself once u
   hit present just 'know' what the user is looking at and present it instead of
   scattering buttos in every screen to present their item?"* So the act moved to
   the shell's corner and read a subject each surface published
   (`@stores/subject`). **Resettled the same day, by that principle read more
   strictly**: a page that **is** a record presses for itself — one quiet button
   on kurji's inspector and one on chunk's editor, binding the record they are —
   so the subject store, its resolution (`subject_of`) and the component that fed
   it (`CastSubject.svelte`) are deleted, and so is the floating disc, its
   long-press and its chevron. §7.12 has the shape: the page owns its press, the
   card owns the questions a page cannot answer, and the per-item buttons and
   `Present.svelte` stay deleted.
5. **The card is the entry point, not a row.** A record's own page sends when
   this hand has a screen; with no screen yet it opens the card *on the record*,
   and the card's `⋯` switches screens. *(Deletes the permanent picker row and
   the standalone cast button's duel with it.)*
6. **Naming is inline, and has one writer.** The card asks once, in a prompt
   prefilled with the device id, when a hand first casts at an unnamed screen
   (§7.4); the name the screen writes is the name the strip reads back off the
   `stage` echo, so a hand never holds a second copy of it. *(Fixes: the field
   that wiped typing every two seconds because the echo re-seeded it.)*
7. **The echo is the only authority.** A request shows as *pending* (the item
   dimmed, "sending"), and every number on the pill and the card is the screen's
   echo; an echo older than the request it does not reflect is dropped.
8. **The freeze.** No verb, row or button may be added to this surface until one
   is removed. The surface is designed, not accreted.

### 7.11 The old open questions, answered
1. **What does "skip" mean on a screen?** A real queue now exists, so it is the
   bed's next item; the phone card's ±10 s remains for a screen with no session.
2. **May the box keep a row per screen?** Yes — two now (7.1), memory-only.
3. **Does the picker list every device in the family, or only screens that are
   up?** Only what is up (stale is dropped for now, the owner's call).
4. **May a screen be named?** Yes — and by a **hand**, not by itself: a screen is
   touch and go (the owner, 2026-11-21, reversing the earlier silence).

### 7.12 The hand's cast selection, for every kind (2026-11-23)

The owner, holding up what slice C built: *"yes build that … let's get what
should happen for any media type and how the user in the hand gets to select
what to cast."* Built, and this is the decision behind it — every media type,
and the exact control a person presses to put it on a screen.

**The gap, in one sentence.** The picker's one `Present` sends *the record the
shell's one element is holding*, and that element is the **music** (§3) — so a
picture, a note, a document or a chunk had no road to the screen at all, and the
road that offers itself (put the picture in the element and then Present it) is
the one road that must not be taken: a picture in the bed's element **stops the
bed**, and §7.3's table says a picture presents *over* a playing bed. Nothing
else was missing. `present` and `dismiss` are C's own verbs (§2), the stage row's
`present` field is the echo, and `Vidni.svelte` already draws every kind — a
note over the music, a picture full-bleed for 8 s, a video exclusive, a record
it cannot read as its id and one sentence. What was missing was **who may
nominate what**, and **where in the hand a person presses it**.

#### The nomination, and why it is a store of its own

A cast used to begin with the element: hold the record, open the panel, press
*Present*. That is a bed-shaped act, so everything that is not a bed needs a
one-record fact that is **not** the element. It is
`@stores/screens::nomination$` —

```
nomination = {record, kind, title, at}   // or null
```

— written by `nominate()` from the record's own page, read by the card, and
spent by the press that writes the cue. Beside `queue$` and `attached$` for the
reason both of those are where they are: those are the two other half-facts a
hand holds about what it *might* cast (an album, a screen), this is the third,
and none of the three is a wire field.

| question | the answer, and why |
|---|---|
| **what is nominated** | `{record, kind, title, at}` — the id a cue names, the kind the surface believes (the same hint §4 gates against the record's probe), and the words the picker says back (`Present *the wall* on the screen…`). `at` is when, and it is the only reason the store holds a clock: the sentence and the picker are about *this* press |
| **who writes it now** | **the record's own page**, through `cast.js::ask_cast`, when it has **no screen yet**: a press with nowhere to send opens the card on the record (or the reel) instead of asking a question first. An open album is a **session**, and `nominate` carries it too (`{session}`), because a reel is not a record |
| **who clears it** | the press that uses it (a nomination is an act, not a mode); **a different nomination** (there is one — a second picture replaces the first); and **the page that wrote it leaving** (`cast.js`'s `ask$` is spent or dropped, and only its own: a newer page's nomination is newer news). A card closed over it clears it too — the person had the choice and did not press |
| **who does *not* clear it** | **the screen dismissing the presentation.** By then it is spent: the cue was written, the screen answered, and what a screen does next is the screen's (§7.3's `until`, a hand's `dismiss`, a `stop`). A hand whose record was taken down reads that off the echo, not off its own local hope |
| **page-session?** | yes, exactly as `attached$` and `queue$` are (§7.2): it replicates to nobody, it is not in a cue row, and a reload loses it. A reloaded hand opens the record's page and presses again — and it still sees the screen, because the screen is still echoing `stage` |

The alternative — putting the picture into `@stores/sound` so the existing
`Present` could send it — was rejected for the reason §3 gives the element its
name: the shell has **one** player, that player is the bed, and a picture in it
would pause the music to show a photo. The second alternative — a popover on the
record, listing screens — was rejected because there would then be **two**
pickers: §7.10.1's fifth decision already settled that the picker is the entry
point.

#### The page owns its press, and why there is no subject store

The corner act's answer needed every surface that **is** a record to publish what
it was showing: a store of its own (`@stores/subject`), a resolution rule
(`stage.js::subject_of`), a component riding the house's strip
(`CastSubject.svelte`), and a claim withdrawn when the surface left. It bought
nothing a page cannot say itself: a page already knows which record it is
drawing, and it is the page a person is standing on.

**Resettled, 2026-11-26 — the page owns its press.** A page that **is** a record
carries **one** quiet button in its own action row, and the button binds the
record it is: `{record, kind, title}`, handed to the shell through
`apps/talebox/cast.js::ask_cast`. Two pages have one, and only two, because they
are the two records a hand opens **with** an action row:

| the page | the button | what it binds |
|---|---|---|
| **kurji's inspector** (`apps/kurji/Inspector.svelte`) — one picture, video, sound or unreadable file | `Cast`, in the action row beside the record's own acts | `{media.id, kind_of(media), media.name}`, and the verb and sentence `cast_of` gives its kind |
| **chunk's editor** (`apps/chunk/pages/Edit.svelte`) — one note, `/app/chunk/edit/:id` | one square icon door, in the column of square doors the editor already draws | `{id, NOTE, title}` — chunk's own word for a note, never a media probe's |

The button's witnesses are `data-cast-record` / `-kind` / `-title` / `-act` /
`-said`, and the last two are `stage.js::cast_of`'s — so the promise on the
button's tooltip and the thing the room does cannot drift apart. **A page's
button is the page's**: it is disabled while the page is still loading its record,
and it exists only while the page does — a drawer, a list row, a picture embedded
in someone's words has no button of its own, and none needs one: the reader taps
the record, the page opens, the page presses.

**What a press does.** With a destination, the press **sends**: the record goes
to that screen in `cast_of`'s verb, no question and no picker, and the nomination
is never written (`cast.js::ask_cast`). **The destination is the room's, in one
order** (`ScreensPanel::destined`, 2026-12-05 — the owner: *"next cast asks again
… ≥2 available screens remember"*): the hand's own attachment (`$attached$` —
attached, that is where it goes); else **one** fresh screen, because there is
nobody to ask; else the screen this page last sent a cast to while that device is
still fresh (`cast.js::last_screen$`, a page-session store beside `ask$`, no
`localStorage` and no wire); else the question. **The panel's own pick is not a
route**: it is a *view* — the row drawn first, the name prompt's subject — and a
second `ScreensPanel` mounts on `apps/auth/Account.svelte`, so routing from it
sent a page's Cast to whatever that instance last looked at.
**A `present` attaches too, and the palm's body is handed over rather than
silenced** — the owner's fork 1 above, with the 2026-12-03 report (*"the user just
asked to cast the image, not move the music"*) answered by `hand.js::hand_over`
instead of by an exemption: a press that arrives with the palm *playing* sends one
act — the session as a `load` when the palm is on its queue's own item (a list
stays a list; the owner, 2026-11-29), else a `play` that names the record — **with
the second it was at**, at that screen, and empties the palm (`stop`, §7.2's act
table), so the music a person pressed to move is not stopped at both ends. With **no destination
at all**, the press writes the nomination and opens the card **on the record**, so
the one question left is *which* screen. There is no third case, and no act that
answers "nothing": a hand holding nothing presses the sound slot, which opens
the same card for the questions a page cannot answer (*this* queue, *which*
screen, a pin, a reel, the bed's transport — §7.13).

**A press that has a screen is a press that can act — attached or not.** The
button a record carries is drawn off one word (`cue.js::cast_door_of`), and that
word exists while **a screen other than this one is up** (§7.13's *no press that
cannot do anything right now*; a screen another hand holds is offered too — a
takeover is legal, §7.4). The hand's attachment is deliberately **not** an input
of it: being on a screen is not *nothing to cast to*, it is the answer to *where
to?* — so **an attached hand's press on another record replaces what that screen
shows**, the same send the first press made, no question and no picker. That is
why the word is re-derived on the roster — `@stores/screens`'
`hand.js::tell_door` keeps it in `cast.js::door$` — and never poked by a press: the owner, having cast a
picture from kurji's inspector, found every record page's `Cast` greyed out until
the hand let go — *"the cast button of the inspector grays out forever
afterwards making me unable to cast anything else"*.

#### One act, one verb per kind

`stage.js::cast_of(kind)` is the whole decision, and it is derived from the
three answers the stage itself obeys (`channel_of`, `exclusive_of`, `hold_of`) —
never retyped, so the sentence a person reads and the thing the room does cannot
drift apart:

| the record's kind | the cue | what the screen does |
|---|---|---|
| music / audio | **`play`** | takes the music's place — the bed *is* this channel (§7.3); what is on top (a note, a picture) stays up over it |
| note / text | `present` | shows over the music until a hand takes it down |
| image (`raster`, `raw`, `vector`) | `present` | full-bleed over the music, until something replaces it or a hand dismisses it — a cast has no clock (§7.3) |
| video | `present` | takes the screen, pauses the music, resumes it when the clip ends |
| `document`, `unknown` | `present` | its name and one sentence, no element; the music keeps playing |

**No verb joined the wire** for this (§7.10.1's freeze applies to the wire as
much as to the panel): `present` and `dismiss` are C's, a `play` of one record is
A's, and which of the two a press becomes is `cast_of(...).act` — the channel's
answer, not a second closed list. `db/cue.rs::VERBS` is untouched, and so are
the two lists that have to move together.

#### What each surface can say, and what it cannot

Why the *item* act is not scattered across screens (the owner's complaint that
killed the first version of it) is not a central rule — it is that only a **page
that is a record** has an action row to put a button in. Everything else says
what it is by being opened:

| surface | what it can cast | how |
|---|---|---|
| **kurji's viewer and inspector** (`Details.svelte`, `Inspector.svelte`) — a picture, a video, a document, a file it cannot read, a sound | that record | its action row's `Cast` |
| **a picture or a video inside a chat** (tavla) | the same record | the tap opens that same viewer (`lib/open_pictures.js`), and the viewer's row is the button |
| **kurji's album view** (`Albums.svelte`) — one album open | the album as a **reel**: `{session}` with every id in its order (`albums.js::reel_of`) | **not a page press**: an album is a session, and a session is the card's *Play this* (`load`) — a reel's button would have to promise *item 1 of 3*, which is the card's sentence, not a record's |
| **a note** on its own page (`pages/Edit.svelte`) | `{id, NOTE, title}` | the editor's icon door |
| **a sound written into a note's body** | the record the body's strip is playing | **not by a press there.** The body is someone else's words and the strip is the house's; the reader taps the sound, its own page opens, and that page's `Cast` is the press (§6's `sound-in-a-note` walks exactly that) |
| **music from rilti** | its own cast path, unchanged: the card's *Play this* carries the queue as a `load`, and a start while attached is a `load` too (§7.2) | the card |
| **tavla's chat** | **nothing.** A conversation has no single record the room is *showing*: a band of pictures is a walk, not a still | — |
| **a chunk's *page*** — the served preview door, a pasted URL, the guest read | **nothing.** A page is not a record: there is no id a cue could name, and a stranger reading a shared note is not the hand that owns the room | — |
| **the machine, the home, the gear** | **nothing**, and nothing may be added (§7.10.1's freeze) | — |

**Deleted by this, in the end** (§7.10.1's fourth decision, twice superseded):
`apps/talebox/Present.svelte` and its five mount points (the first settlement),
and then the corner act itself — `apps/talebox/CastSubject.svelte`,
`@stores/subject`, `stage.js::subject_of` / `subject_act`, the
`@utils/media_html` mount beside the house's strip, the chip's derivation
(`cue.js::chip_of`), and the floating disc with its long-press and chevron (the
second). What is left is a button on the two
pages that are records, and the card for everything else; a chat and a served
page have no record to press, which is the honest half.

**rilti's road and this one are two acts, not two spellings of one.** A queue is
a *session* — an album that plays through, with an index the screen follows
(§7.2) — and casting one is `load`. One record — this picture, this note, this
voice clip — is not a session and must never be cast as one: it has no next
item, and a screen that showed a picture as "item 1 of 1" would offer a skip that
means nothing. They meet where it matters: the same picker, the same screens
list, the same echo, and one strip that says which of the two is on. **An open
album is the case the owner named himself**: *"id say the album if the user is in
an album (kurji view) if he's on a single image on the inspector then a single
still"* — which is exactly the two roads above: the album is the card's press,
the still is the page's own.

#### What the picker says, for every kind

Four things, and the fourth is the new one.

1. **which screens are up** — the fresh `stage` rows (`screens$`, §7.1's 45 s),
   each with its name (or its id) and what it is showing;
2. **which record a press will cast**, when a surface nominated one: its title,
   the kind's own word (`stage.js::word_of`, so a hand says *a picture* about
   the thing the stage draws full-bleed), and what will happen;
3. **what a press will do — one sentence**, `cast_of(kind).said`, the same
   words the page's own button carries: *it takes the screen, and the music
   pauses until it ends* (a video), *it shows over the music until you take it
   down* (a note, and a picture — a cast has no clock), *it shows for 8 s, then
   the reel moves on* (an item of a slideshow), *it shows as its name and one
   sentence, and the music keeps playing* (a document, an unknown);
4. **and when the thing is a sound, the road that was already there is the
   road**: the picker's *Play this* casts the queue as a `load` when the hand
   holds one, and the single record as a `play` otherwise — unchanged, and the
   line above the buttons names which of *Play this* / *Present* the sentence
   belongs to, so a sound's *Present* cannot promise to show what the stage
   would refuse.

**And it is one question, not two.** A hand already driving a screen presents to
*that* screen and nothing is asked; a hand driving nothing gets the screens list
and one press. That is §7.10.1's fifth decision read strictly — the picker is
the entry point when there is a choice to make — and it is why a page's press
with a screen never opens a second list of screens.

#### What each kind does, and how it comes down

§7.3's table is the law and this slice adds nothing to it: exclusive for a
video (the bed paused, resumed where it was when the clip ends), present-until-
a-hand for a picture (a cast has no clock, §7.3's modes), the bed keeps playing
under a note, a sentence for an `unknown`. What is new is only that **all of
them can now be sent** — and taken back:

- **`Dismiss` works for all of them** — C's verb, the record off the stage row,
  the same 2 s fade out for a note, a picture and a video, and the bed's place
  untouched (a presentation is not a session change, §7.3);
- **a second hand's `present` supersedes** the first's, exactly as its `play`
  does: LWW by `(at, from)` on the cue row, the loser told "Another hand took the
  screen" (§7.4), which is the same sentence a taken session gets;
- **while its record is on the screen the hand's strip says so, off the echo**:
  the screen's name, its bed's clock and place, and `a picture over the music` /
  `a video on the screen` — `strip_of`'s `over` and `over_said`, built from the
  stage row's own `present` (`{record, kind, at, until?}`) and `word_of` +
  `bed_under`, so **the echo is the only authority** (§7.10.1's seventh
  decision, A's rule). A hand that presented something and was refused reads
  nothing there, because nothing is up;
- **and the screen's own row says the same thing** (`stage.present`): the record,
  the kind, when, and — inside a **reel** — the `until` its 8 s ends on. A hand
  that presents a reel is not guessing: the row carries the second.

#### A note on the wall: rendered, live, and fitted or scrolling

The owner, 2026-11-26: *"when presenting a chunk we shoudln't be presenting raw
markdown but the rendered one (and it should update in real time) like the
preview used to do… additionally what if a chunk overflows the container of
what's visible in the screen what then?"* — *"slow scroll sure"*. Three things,
and none of them needs a remote:

- **rendered** — `Vidni.svelte` draws a note through `apps/talebox/Note.svelte`,
  which renders the body with `@utils/formatting::bodyToHtml`: the house Marked
  instance and its media substitutions, exactly what chunk's own preview draws
  and with the same policy (`{@html}` on a note trusted as written; the preview
  takes no second sanitiser either). A body that says `## a heading` draws an
  `<h2>`, never those four characters. The room's reading size is **fixed** —
  `1.6rem` body, `2.8rem` title — because a wall is read from a sofa; a phone
  narrows the measure, it does not shrink the type.
- **live** — while a note is presented the screen subscribes to `chunks/{id}`
  and re-reads it on a write, debounced (120 ms, so a save and its props block
  are one re-render); the item on the stage is refreshed in place, so the wall
  redraws without a reload and without a re-cast (`screen.js::watch_note`). The
  crawl keeps its place rather than jumping back to the top when a note grows.
- **fitted or scrolling** — a short note sits centred. One taller than the room
  keeps its **title pinned** and the body **crawls at `note.js::READING_PX_S`**
  — 40 px/s, a room line a second — then **holds at its last line**; the
  distance is the box's own scroll extent (`scrollHeight - clientHeight`, which
  is what the wall reports as `data-note-distance`), the duration is
  `scroll_of`, the position at a frame is `crawl_at`, and both are cells
  (`note.test.js`). Under `prefers-reduced-motion` nothing animates: the note is
  drawn from its top and cut where the room ends (`data-note-plain="cut"`),
  because a crawl is an animation and the cut is this house's one answer to one.

**And a `present` does attach the hand** (the owner's fork 1, kept in the
2026-12-05 pass): it did full circle — the card claimed, then the claim was
deleted on 2026-12-03 because claiming *paused* the palm's music with no row
saying so, and now the claim is back with the reason it was safe all along,
`hand.js::hand_over`: a press that arrives with a body playing carries it to that
screen and leaves the palm **empty** rather than paused, and a palm that moved
nothing is only paused (`attach`'s own word, and the row it still draws —
`Screens.svelte`). `hand.js::cast` attaches on `load`, on a record-naming `play`
and on `present` (`hand.js:640`), so what the card says about the presentation is
read off the echo's `show` and the hand's bar *is* that screen's.

#### At most once, and never replayed

§7.2 holds unchanged, and there is nothing here for it to notice:

- **the intent is still one act**, applied at most once by the box — exactly as
  `play` is — and a `present` is an act, not a message with a lifetime;
- **the nomination is not a command.** It never leaves the hand's page, no
  socket sees it, and `at` is not compared with any cue's: it is the clock on a
  sentence;
- **a focus or visibility re-read reads `stage` and never replays a command**
  (§7.2's redelivery rule). Coming back to a hand whose picture is still up draws
  it from the echo's `present` — which is also why the strip's phrase comes from
  the row and not from the nomination: the nomination is gone by then (it was
  spent by the press), and the row is what is true.

#### What it costs, and what is deliberately not here

- **Nothing joined the cast surface.** No verb, no row, no button on the card
  (§7.10.1's freeze): the picker gained two **sentences**, and an entry point
  *left* it (the page presses itself). The panel's `Dismiss` stays because it acts on the record the echo
  says is up.
- **No popover, no per-record screen picker, no second cast surface.** One
  component, one store door, the shell's one picker.
- **Not built: a press inside a record's body, or beside the house's strip.**
  `@comps/Player.svelte` is five apps' and the served page's strip, so an act
  mounted with it would be a second press on every sound in the house —
  including pages with no core. A body is not a page: the record's own page is
  one tap away, and that page's button is the press. (Its **transport** is not
  that act: while a screen stands the player draws the bar and its play/pause
  and seek are the bar's — §7.2 — which is where a press already goes.)
- **Not built: pinning a record from the page's press.** A pin is §7.5's `pin`,
  and it is the card's row, where the hand has already been asked which screen:
  the page's press is "show this now", and the card is where the rest lives.
- **Proved by the pixel lane through the surfaces a person uses**: `picture-on`,
  `video-on`, `note-on`, `sound-on`, `page-on`, `sound-in-a-note`, and — the
  second half of this slice — `rendered`, `live`, `scroll`, `still`, `reel` and
  `corner` open the record where it lives, press **the page's own button**, and answer
  the picker only when there is no screen yet (§6). The two red proofs are by
  name: the 8 s timer put back on a single picture fails `still`'s
  `a_presented_picture_is_still_up_after_twenty_seconds`, and a note drawn from
  its raw `body` fails `rendered`'s `a_note_is_drawn_rendered_not_as_markdown` —
  **both run, both read off the lane's own line.** The walk is green at
  `1600x1000`; `390x844`, `vidni-web` and `vidni-pair` were last run before this
  half and are the merged verification's to re-take.

### 7.13 The hand's panel is three rows, and every press on it can act

> **Built, 2026-11-25.** The owner, twice: *this menu is still really heavy with
> buttons and actions*. The panel had nine buttons and three sentences in the
> attached state (the screenshot he sent: `Play this`, `Present`, `Dismiss` /
> `Pause`, `Skip`, `Stop` / `Detach`, `Take it with me`, `Release to its home`,
> and `Another screen…`), and two of the nine could not do anything at all.
>
> **Resettled, 2026-11-26 — where the card lives, and what opens it.** It is not
> a disc and never stands over an app's own UI: it crops up in `Shell.svelte`'s
> **`.corner-stack`**, under the identity card, and it is **down** unless asked
> for. Two doors open it — the **sound slot** (`@comps/SoundPill`'s `open`, a
> press anywhere but the wave and the play button: home's strip and the shell's
> both), and **a page's own press with no screen to send to** (§7.12). `✕`,
> `Escape` and a second press on the slot put it away. Pairing left the card for
> the family page (§7.9), and so did the floating disc, its long-press and its
> chevron.
>
> **Trimmed, 2026-11-28 — every press on the panel says what it does.** The
> two `Cast` buttons became one (it sends what the hand holds), `Stop` left (it
> wrote the same groups as `release` and differed only by a silent detach, and
> `Let go` is that press made explicit), `More…` went with them (three rare
> words fit one line of the card), and the words for the relationship collapsed
> to three: `Cast to <n>`, `Cast to a screen`, `Let go`.
>
> **A hand holding nothing has no slot, and so no card.** The pill renders only
> while the bar has a record (`held`, `Shell.svelte`), and the card is the pill's
> door: a hand with nothing playing and no page press has nothing to cast and no
> card to ask with — the launcher is that road. Said plainly because it is the
> one place the disc was always there and the card is not.

The shape, and the rule it is made of:

| row | what it holds | why |
|---|---|---|
| 1 | the bed's transport: `Play`/`Pause`, `Skip` (a film's own `Back`/`Forward`) | the same presses the screen's own hairline wears (§7.3) — the hand is a remote, and a remote has one transport. **No `Stop`**: it wrote byte-identical groups to `Empty it` (`cue_acts.js:253-254`) and differed only by silently letting go of the hand — which is `Let go`, a press of its own (row 3) |
| 2 | **one record, one press, and its word is always `Cast`**: what the hand is really holding — the queue's session when the element is carrying the queue's own item (a `load`, `ScreensPanel.svelte:308`), else the record the element holds, in the verb `cast_of` decides from its kind (`play` for the bed, `present` for anything the stage draws, `ScreensPanel.svelte:310`, `:667`) — plus `Dismiss` when something *is* up | **one act, one word, one press** (`ScreensPanel.svelte:883`): the page's own press says `Cast` and so does this, and `cast_of`'s sentence is the button's `title` (`Cast: it shows the picture.`) — so `Play this` and `Present` standing side by side, the same offer written twice (§7.12), is gone and neither word is drawn any more; **the two `Cast` buttons the panel grew back** (a `data-cast-present` beside a `data-cast-play`) are one press now, and `data-cast-play` is the one hook. A hand can hold a queue *and* a record at once (an album queued behind the voice note in the palm), so the row says which one it means: the queue when the element is on the queue's own item — the id the queue handed `play`, which is `@stores/queue`'s own `departure` equality — else the element's record. **The press brings its own body**, so the door carries nothing (`screen_door.js::take`'s `carry`); the one exception is a `present`, which rides *over* the bed and so keeps the palm's handover (`hand.js::hand_over`). `Dismiss` is a *different* act, so it stands beside the record's press, not in its place |
| 3 | inline under the row: `Let go`, `Take it with me`, `Empty it` — each drawn only where it can act | rare acts, one line (`ScreensPanel.svelte:941-950`). **The `More…` disclosure is gone** (2026-11-28): once row 2 was one press and row 1 had lost `Stop`, the three words fitted the card's own content width — 246 px of 327.6 px at `.acts`' 12.16 px type, padding, borders and gaps included, measured in a font wider than the house's — so a press that only revealed them made a person press twice. `Let go` is drawn on the screen this hand is on, `Take it with me` only with a session to carry, `Empty it` only while the screen holds something. **`Cast` is not here** — attaching is the row's own door (§7.14) — and neither is `Another screen…`, which was a row of the old card: the room's list is where a screen is chosen |

**A page's record is not row 2.** Row 2 is what the *hand* is holding; a record a
page bound goes to the screen the hand was on without ever appearing here
(§7.12), and it appears in the card only as the *nomination*, when there is no
screen yet and the one question left is which one.

**The card reads the bar, and keeps no third copy.** Every screen fact it draws —
attached, which screen, its place in the item, its clock, `playing` / `paused` /
`nothing playing` (one table, `cue_said.js::state_said` — the blank screen says
the same word on the bar and on the card), what is over the bed, the name a hand
gave it, the home it lands on, and why nothing played — is `@stores/bar`'s
(`strip_of_bar`, the same derivation the sound slot draws). What only the card knows stays on `@stores/screens`' claim: the row it
read (`$claimed$.stage`) and the act in flight (`pending`). The rest of the old
card state — a cue row under a second name, a drift counter, a request on its
way — left with §7.2's mirror, and the screen's own `stage` row answers the one
question the bar does not ask — is there a presentation a `dismiss` may take down.
Nothing is copied into the card and nothing is remembered twice.

**No press that cannot do anything right now.** This is the row that bit:

- **`Dismiss` exists only when the echo says something is up** — and not when
  what is up *is the screen's home*: a hand's `dismiss` cannot take a pin down
  (§7.5: *to take a screen off its pin a hand pins the gear*), so a frame's
  picture would have worn a dead `Dismiss` all day. `cue.js::dismissable_of` is
  the whole rule (a pure cell), and the panel draws the press off it. An edge
  case, said rather than hidden: a *cast* of exactly the record a screen is
  pinned to
  reads as the pin and loses its Dismiss, because the echo's `present` carries
  no `pinned` field (`db/cue.rs::Present`) and a hand cannot tell the two apart —
  a missing press is the honest half of that guess.
- **Row 2 is empty when the hand holds nothing and nothing is up.** The old
  panel offered `Present` over an empty hold, which the screen refuses.
- **`Dismiss` does not replace the record's press**: a hand may put a picture on
  the screen while a note is there (the wire's `present` replaces, and the lane's
  `vidni-web` walk does exactly that), so the row holds two presses when both
  acts are true and one otherwise. Had `Dismiss` *taken the place* of the
  record's verb, presenting over anything already up would have needed the
  record's own surface — a real loss for the sake of one button.
- `Take it with me` is **drawn only with a session to carry** (a session to leave
  behind), and `Empty it` only while the screen holds something: a press that
  cannot work is not drawn at all (§7.13's rule above).

**Detached is the same three rows with row 1 absent** (§7.2's table: the hand's
bar is its own again, and the screen keeps playing what it was), not a second
shape — the panel used to collapse to two buttons and a sentence.

**`Let go` and `Take it with me` are not the same press** (§7.2, read again
rather than folded): letting go is the *relationship* — the hand's bar is its own
and **the screen plays on**, nothing changes; taking it with me **moves the
session** into the palm at the echo's position and sends the screen home. One is
where the bar is, the other is where the music is, so both exist, one word each.

**One line of state, not three.** The strip already says the screen's name, its
place, its clock and what is over the bed, so the panel no longer says `Playing
on <device>` beside it; `data-cast-status` now carries only a *sentence* the
hand is owed (a takeover, a holder, a screen gone quiet — §7.4, §7.6, said once
in `cue.js::claim_said`, which the room's own strip reads too, §7.14) and the one
case the strip cannot say (a screen picked a beat ago, its first echo not yet
landed). The third sentence — `Play this: it takes the music's place on the
screen.` — is the promise **of the button that is right there**, so it moved into
that button's `title`.

**A text control in `#chrome` is reachable by the pointer.** The owner,
same day: *i can't type on the pair text input or on the name input..?* — and the
cause was one CSS line, not these fields: `#chrome` is transparent to the pointer
by decree and armed only `:is(a[href], button)`, so a **press on a field fell
through to the page behind it**, the field never took focus and the keys went to
the document. The rule now names the controls (`input, textarea, select`) **and `summary`** —
§7.13's one quiet press is an `HTMLDetailsElement`, and a disclosure whose
summary the pointer cannot reach is a fold nobody can open. The general truth is
the reason it is a list of controls and not a panel: the chrome's own Ctrl-K
search field was dead to a click for the same cause, arriving alive only because
`Search.svelte` focuses it itself. And a field that exists only to be typed into
takes the focus when its row opens (`use:focus_here`), which is what a person
expects from a press that exists only to be typed into.

**The card arms itself, and it is the one sheet that does.** The card became
`#chrome`'s own surface (2026-11-26): it hangs in the machine's corner and never
stands over an island, so arming `.picker` (`pointer-events: auto`) hides
nothing — there is no app's UI under a corner card. Its own padding is the
card's, its field takes the focus (`use:focus_here`), and its `⋯` opens to a
press. The layer's
`:is(a[href], button, input, textarea, select, summary)` list remains the rule
for the rest of `#chrome` — the Ctrl-K search field above all, which arrives
alive only because `Search.svelte` focuses it itself.

**One of the two fields left this layer** (2026-11-26): pairing moved to the
family page (§7.9), which is an *island's* page and takes the pointer the
ordinary way. The card's one field is the **name**.

Whether chrome *surfaces* answer the pointer as surfaces (the search takeover
already does, per-surface) is chrome's question, and it is in §8 — but the cast
card is no longer the example: it opted in, because nothing is under it.

**The lane was blind to this class**: every run typed with the focus handed over
(a driver library's `page.type(selector)` focuses its subject), so no cell had
ever asked whether the *pointer* reaches a field. `cdp.mjs` gained `type()` —
character events into whatever has the focus, naming no element — and the cells
(`hand-pick` for the family page's pair field, `named` for the card's name field)
hit-test the field's own centre, make a **real** press there, assert
`document.activeElement`, and then type. §6 names them and their red proof — `named`'s is deleting the card's
own opt-in, and the pointer at the field's centre then finds the chrome behind
it.

### 7.14 The hand's room, state by state

> **Built, 2026-11-28.** The owner, with home's 580 px card in front of him:
> *"now look how ugly the row is in home… the wave eats most of the width, the
> sleeve is a thumbnail-sized dot, the words are ellipsised to uselessness, and
> the screen name reads as a stray tag."* And the standing demand: **no state of
> a screen, in a hand, that does not look right and say what is happening** —
> with the control that state can use, attached and detached.
>
> The room is `apps/talebox/Screens.svelte` — one component, both mounts
> (the launcher's corner `<Screens all />`, home `<Screens />`). Every question
> it asks is a pure rule in `apps/talebox/cue.js` (`room_pose`, `title_of`,
> `over_said_of`, `held_said_of`, `claim_said`, `pending_said`, `poster_of`),
> with `@stores/bar`'s three for the bar; the surface only draws them.

**A row is a card, two lines and a floor.** The sleeve (2.4em, a real thumbnail,
not a dot), then *what* on it in strong and *where in it* faint — what is up over
the sound (`a picture over the music`), who it is by, where in the list, and
whether another hand is driving — then a small right-hand column with the clock
over the screen's name (`▭ Kitchen`), then the row's one glyph. The wave is the
row's **floor**, the full width under the words: the sound's own shape, so the
eye reads *how far in* without a seeker to fight the title for width. The
**screen's name is a label, never a tag** — the family's mark and the same type
at the same place on every kind of row.

**Every row is the door** except the bar that is already the screen's; the one
control on a live row is that screen's own transport (`cue.js::press_of`), sent
at the device and attaching nothing.

**The door is always there, playing or not** (the owner, 2026-12-03: *"make the
casting button always be there if there's any screen (active or inactive) as long
as the player is open… when hitting on it to attach if there's more than one
screen active or inactive it should always ask the caster component to see where
to attach to"*). `cue.js::attach_row` reads **every** screen the picker's own
list holds, not only a playing one: an idle screen is where the *next* play
lands, and the `active_of` filter it replaces is why the button vanished
whenever nothing was audible. Four readings, one row: **no screen** → `null`;
**one** → `Cast to <its name>`, and the press attaches there (that screen's own
transport rides beside it, `control_of`, when it is making a sound); **more than
one** → `<n> screens` and `act: "card"`, because *which* screen is a question a
one-line row may not answer — the press opens the one picker this house has
(`@comps/ScreenDoor`'s `ask`) instead of guessing or going quiet; **attached** →
the same row and the word `Let go` (one word for one act, §7.13 — the strip
beside it names the screen).

**A row that leaves leaves in one frame** (`#268`, the owner's 17.78 s of home at
60 fps). The bar and the row are two surfaces of one slot, and the room plays no
outro on either: the bar is an `{#if}` (Svelte removes it at once) and the row is
a **keyed `{#each}` item**, which Svelte 4 removes with `outro_and_destroy_block`
— *the item's DOM stays in the flow until every pending outro inside it ends*.
A guest on a row is therefore a layout decision, not an ink one. Measured, before
the rule: the attach at 6.567 s mounted the bar in one frame, and the row it
replaced stood under it at **full ink for ten frames** (n=395…404) — 86 px tall,
so every strip below the room sat **122 px** below where it had been (and
**93 px** below where it settles) until the row went at 6.750 s — while only the
wave inside it was actually fading (`@utils/dip`'s 170 ms). So the
row's wave draws no `out:` (`apps/talebox/screens.test.js` holds the compiled
surface to it), and the room's transitions are one frame wide. **What still
moves, and is the state change**: the bar is a taller object than the row it
replaces — 115 px against 86 px, the 38 px strip being the difference — so
attaching pushes the page's strips below the room down **29 px** in the same
frame, and detaching brings them up the same 29. Reserving that band in every
detached row would say *the strip is here* about a card that has none, so the 29
stays.

**Attached is one object.** The bar and the strip under it are one card: the
screen plays in the bar, and the strip *is* the screen it plays on — `▭ Kitchen`
and the **let-go** at its right end, in a word, where a thumb releases a thing
it holds (the owner's sketch: *"move it to another row at the bottom with
corners on bottom sides that still feels like part of the control row… to give
the idea that we're attached to another device"*). The strip is also where the
sentences go: `sending…` for an act in flight (`cue.js::pending_said`) and the
row's `error` (`won't play: …`). **This hand's own sound wears the same shape** with the cast card as its one
press — the owner: the detached pill *"looks related to nothing"* — and the
let-go gone from the capsule. It is **`ScreenRow`** that draws it now
(`Screens.svelte:208-211`'s `own_row`, `door: $door$`, mounted at `:404-411` as
`shape="sound"`), and the room mounts no pill at all (`screens.test.js:523`).

**No foot on the hand's own card** (the owner, 2026-12-03: *remove the row that
says this hand + cast button and instead put the cast button on the left side of
the controls like we did in rilti's player*). The strip under the pill that said
`this hand` on one end and *Cast* on the other is gone: the cast door is the
**first control** in the row now (`ScreenRow.svelte:159-169`, the screen glyph,
drawn only when `$door$` says there is a door to open), before ⏮/▶/⏭ — the order
rilti's bar settled on. **`@comps/SoundPill`'s own cast button was deleted**
(2026-11-28, the audit): `cast`/`cast_on` drew a button no caller could reach —
the component's one mount (`Player.svelte:668`) neither sets them nor listens
for `on:cast` — and a door nothing presses is not a shape the docs may take for
the built one.

**The bar is the row's, not the pill's.** `SoundPill`'s `bar` pose (the words
out of the wave and into the layout) went the same day and for the same reason:
its one mount passed none of it, and the room's two shapes — the bar and the
strip under it — are `ScreenRow`'s (§7.15). What the pill still
shares with the row is what it always shared: the three glyphs, the seek and the
clock in one place, so a transport cannot drift between a chat's strip and the
room. **A film's next is its own +10 s**
(`@stores/screens::bar_skip`): back and forward mean something on every medium
the bar can be, the mirror of `bar_prev`'s −10 s, and no dead arrow on a film
(§7.11.1's *±10 s for a screen with no session*, now on the bar as well as the
card).

**The room's head is the attachment's, not the surface's** (`cue.js::room_pose`,
four poses):

| pose | when | the row | the presses |
|---|---|---|---|
| `own` | no screen | this hand's own sound (and the list of screens) | the pill's transport, its seek, `Cast` |
| `bar` | attached, the screen's reading in hand | the bar and the strip | back, play/pause, next, seek — and the let-go |
| `landing` | attached, **the first echo has not landed** | `▭ <name>` and `waiting for the screen…` | the let-go |
| `quiet` | attached, the screen went quiet (row deleted or aged out) | `▭ <name>` and `The screen went quiet.` | the let-go |

`landing` is the pose the bug lived in: a hand that had just attached drew **the
palm's own last song** for as long as the box took to answer, because the room
decided *attached* from the echo alone. `own` is the only pose that draws the
hand's own row — *one sound is one row* (§7.2) — so neither `landing` nor
`quiet` can fall back to it. The one sentence about the relationship (a takeover,
a holder) is `cue.js::claim_said`, the same fold the card's `data-cast-status`
reads, so one screen cannot be *held by ruben* in the corner and *another hand
took it* on home; a **holder is also a row's tail** (`held by tablet`, §7.4).

**What every kind shows, attached and detached:**

| on the screen | detached row | attached bar |
|---|---|---|
| **a bed playing** (album, playlist) | sleeve, item title, artist, `2 of 6`, clock, ■/▶, the wave; the whole row attaches | the bar's clock and place, back (`0:00` this song, or the item before inside its first ten seconds — `press.js::press_act`, `stage.js::left_of`), next (`index + 1`, and nothing at the last item), the same four acts the room's arrows press |
| **a bed paused** | the same row, the wave quiet, the glyph is ▶ | the bar, paused, the same three presses |
| **a bed whose list this page has not read** | — (the bar's own state; a roster row resolves its words at the list's owner) | the name line says `reading the list…` (or `the list is gone`, a refusal), no transport and no place: the item's words are the owner's, and `blank` is not their word |
| **a lone record** | sleeve, its name, its artist, the wave | back is the record's start; **no next** — a record has no list |
| **a film** | poster, the film's name, `a video on the screen`, the film's own clock, ▶/■ (its own `present_toggle`) | the film's own clock, −10 s / +10 s, no next item |
| **a still** (a picture, a note) **over nothing** | the sleeve is the picture; the row is **words, not a clock**: `a picture` / `a note`, no wave, no seeker, no glyph | no seek, no clock, no play: `a picture` on the line, the let-go on the strip |
| **a still over a playing bed** | the bed's sleeve and title, and `a picture over the music` in the second line; the bed's clock and glyph | the picture's sleeve and the music's clock; the bed's transport |
| **a slideshow (a reel)** | `a slideshow` and where in it, no seeker (a reel is not a clock) | words, the let-go |
| **a screen holding nothing** (at the gear) | the name leading, where it rests (`the gear`, `an album`, `a picture`) as the tail — dimmer, and the whole row attaches | nothing to press: where it rests on the line and the let-go on the strip |
| **this hand's own sound** (detached only) | the pill (sleeve, back, play/pause, wave, clock) and `this hand` on the strip with `Cast` | — (one sound is one row) |
| **another hand holds it** | the row's tail says `held by <who>` (§7.4) | the strip says it too (`claim_said`) |
| **an act in flight** | — (the row is where it lands) | the strip says `sending…` |
| **a refusal** | the row's glyph is missing where nothing can act | the strip says `won't play: …` (§7.6) |
| **gone quiet / taken** | the row is gone; the bar's pose is `quiet` | `The screen went quiet.`, the let-go |
| **the empty room** |  home and the corner say nothing (a strip that has nothing is silent) | — |

The cells behind the table are `apps/talebox/screens.test.js` (each pose and each
row reachable in the source), `apps/talebox/cue.test.js` (the folds),
`common/stores/bar.test.js` (the bar's three questions) and
`common/comps/sound_pill.test.js` (the two shapes).

### 7.15 The row this page draws — one fold

**A hand's page holds three readings of one row**, and they used to be three
spellings of one idea: the act still on the glass (`cue_read.js::pressed_row`),
the box's answer to this page's own write (`rows_with`), and that answer's own
comparison in `@stores/screens` (`!before || next.at >= before.at`, written on
every reply). They are **one function** now — `cue.js::drawn_row(row, heard,
drawn)`: a row, what this page has **heard** back about it, and what it has
**drawn** over it, answered as the row a surface shows.

- **`heard`** is the box's answer to this page's last write — the reply is the
  standing row (`slepau/chunk/src/socket.rs`), the freshest reading of that
  screen the page will get, because the presser never hears its own
  `stage/{device}` notice (`common/src/socket.rs` skips a value its own socket
  sent). It outranks the row until **the row's own stamp reaches it**, and a
  stale answer never walks a newer row backwards.
- **`drawn`** is the hand's in-flight act (`{at, by, groups, patch, stamps?}`):
  its group values are projected over the row until the row's group carries the
  box's stamp of the act (`stamps`, from the answer). The moment it does, the
  projection is a **no-op** — a press is on the glass at the speed of a press,
  and never newer than the truth for longer than one round trip. **A clock it
  moves is anchored at the act** (§7.1): the drawn row is as old as the press
  (`heard_at: at`, `age_ms: 0`), `patched` draws the second the press starts
  (the row's own paused second), the second it stops (the bar's extrapolation),
  or the target a `seek` names — and the row's other clock is carried to the
  same instant. So the echo's own number is the number the glass already shows.
- **one comparison, spelled once**: `cue.js::outranks(at, than)` is `at >=
  than`, and it is both questions — the answer outranking the row, and the row's
  witness reaching the act's stamp. Both sides are **the box's** clock (§7.2),
  so it is one clock comparing with itself, never a page's.
- **nothing to draw answers the row itself** — the same object, never a copy,
  because a caller that republishes a row it did not change must not make every
  reader redraw. The roster is the same function over a list
  (`cue.js::drawn_rows`): every screen the box lists, plus the write-answers of
  screens a press reached before the roster named them.

**The cells.** `common/stores/room_draw.test.js` is the one that needed the
room: a projection exists only *between* a press and its answer, and the
answer's rank only *between* the answer and the roster's catch-up — two arrival
orders a cell has to walk (`box.step`), which is exactly what the fake box
(`common/stores/room.js`) is for. `apps/talebox/cue.test.js` holds the folds
that are pure: a **redelivered answer** (the same stamp is heard — `>=` — and
the projection over it is a no-op), a stale answer that loses to a newer row,
and an answer for a screen the roster has not named (no room cell: the fake
answers a read when it is *delivered*, so a roster frame there cannot be staler
than the answer that named a screen).

**What is not folded**: `answered` is still a map keyed by device in
`@stores/screens` (a page keeps one answer per screen, and `acts` one act), and
`drawn_row` normalizes nothing — the returned row is the row that won, wire
shape and `device` included, because a surface draws it whole.

**The same pass's five cuts**, each with its cell:

- the cast card's **Skip** names the list's length (`{of: $bar.of}`), as the
  bar's own arrow does: a skip at the last item asks for nothing (§7.2's act
  table; `cast.test.js`, and `cue.test.js`'s `act_of` cell for the act a press
  with no bound would have named);
- the room's **next control is drawn only where there is a next**
  (`$bar.index + 1 < $bar.of`): a list is not a ring, and the last item's arrow
  was a press that asked for nothing (`screens.test.js`);
- a **`present` names the clock zero** — a body is a new clock, and without it a
  new film's row carried the old film's seconds until its first sample (§7.2's
  act table; `cue.test.js`);
- a device states a **`show` clock only for the body the row names**: a pinned
  film is the idle, and a show clock over a `show: null` is refused by the box
  with the screen's own liveness (§7.5; `common/stores/room_pin.test.js`);
- the **fake box's roster rule is the box's** (`applied && (chose || before !=
  listed(now))`): a screen appearing re-lists the room, which the fake did not
  model (`common/stores/room_roster.test.js`).

## 8. Unverified, and not built

- **How long a press takes on a real network.** The desk can prove the order of
  the frames (`web/common/stores/room.js`'s fake box counts them) and nothing
  about a phone on wifi, so the number is the owner's: **a cue trace, off unless
  asked for**. `?cue_trace=1` on any page's URL turns it on (and
  `localStorage.cue_trace = "1"` for a television that boots straight in; `"0"`
  either way turns it back off), and with it down every door in the tree calls a
  function that returns — no listener, no timer, no clock read.
  One line per stage, on `performance.now()`, numbered per press (`#1`, `#2`):
  `press` (the act a surface asked for), `act sent` → `act acked` (`rtt` is the
  hand's whole round trip: the write, the box's merge, the answer), `heard hand`
  (the row the hand re-read after the box pinged it — the reply already carried
  it), `heard screen` (the act landing on the screen that draws it), `facts ask`
  / `facts got` (the record's description, one round trip, serial before its
  bytes), `media ask` (the element pointed at the record), `first frame`
  (`loadeddata`/the picture's `load` — the picture is up).
  **The two ends have no clock in common and the trace never subtracts them**:
  a line carries the box's own stamps beside the page's `+ms` — `row.at`,
  `bed.at`/`show.at` (`db/cue.rs`'s merge clock) and `age` (`cue_age.js::age_of`,
  the age the box served the row at) — so the hand's `act acked` and the screen's
  `heard screen` are lined up by the same `bed.at`, the hand's `rtt` is the
  hand↔box leg, the screen's `age` is the box→screen ping + the screen's re-read,
  and `first frame`'s `ask=` is the screen's own work after that. A chain lapses
  sixty seconds after its first line, so a page left alone prints nothing; a
  `heard hand` line about fifteen seconds after a press is the screen's beat, not
  the press (`STAGE_BEAT_MS`). The trace changes no behaviour and holds no state
  a store reads (`web/common/stores/cue_trace.js`).

- **Whether chrome *surfaces* should answer the pointer as surfaces.** `#chrome`
  is transparent by decree and arms a list of controls (`shell.scss`); the cast
  card now opts in as a surface of its own (`.picker { pointer-events: auto }`,
  §7.13) because it never stands over an island. What is not settled is the
  general rule — the search takeover opts back in per-surface too, and is the
  precedent for doing it everywhere the layer draws a sheet. The question is
  this line: which chrome surfaces answer the pointer, and is that one rule or
  one opt-in per surface? Built the smaller thing (the list plus the card's own
  opt-in).

- **What a real television and a real tabletop report** (`UiModeManager`'s answers,
  and whether `FEATURE_TOUCHSCREEN` is false on either): the desk can read only
  the code path, so the owner's TV is slice 1's measurement. The answer is
  logged (`commands::hardware`, `adb logcat -s Talebox`): `This device says
  ui_mode=… touch=…` when Kotlin answered, `The device wouldn't say what it is`
  when the plugin call failed and Rust drew a desktop's hand — one line, not an
  inspector.
- **Whether a screen's display actually stays lit.** The page asks when the pose
  settles (`@stores/pose` → `commands::screen_awake`, `pose_awake.test.js`),
  Rust passes it through, and Kotlin sets or clears `FLAG_KEEP_SCREEN_ON` on the
  activity's window (`Vidni.kt::awake`, re-applied on the way in from
  `MainActivity.onResume`) — but no desk runs an Android window, so the flag's
  effect is the owner's to see: **a screen left alone stops dimming, and a phone
  that turned hand sleeps as it did before.**
- **Whether a television's wifi actually carries the discovery probe** (§7.9.1).
  The desk proves the responder on loopback and the page over a faked
  `nearby()`; what neither can prove is that the owner's access point passes a
  broadcast on port 47823, whether it lands on every box in the house, or what
  the reply looks like through the Android app's own socket on a Google TV.
  **The owner's check, and the only proof of the thing worth proving**: install
  the app on the television, and see it list the house before anyone types.
- **Whether a TV's own remote reaches the app at all, and as what.** The desk's
  answer is structural only (`remote`, §6): no control takes the focus, the
  vertical pair moves nothing, and a real `Enter` on the ground toggles the
  transport — in chromium, with keys a browser synthesizes. Whether a
  television's `KEYCODE_DPAD_CENTER`/`KEYCODE_ENTER` reach the activity's
  `dispatchKeyEvent` (they must: it is the window's key entry), whether the
  remote has a `KEYCODE_MEDIA_PLAY_PAUSE` that reaches it rather than the media
  session, and whether the bridge's replay lands as the page's key are the
  owner's remote and his eyes, not a lane's.
- **Whether the television's home row draws the banner we rendered**, at the
  size and crop the launcher chooses: `android:banner` is proved present and
  resolvable in the packaged manifest (§1), and the picture itself is
  `optics render`'s — but a leanback launcher's own crop, its focus zoom and its
  light/dark ground are only seen on the device.
- **What `blur(48px)` on a 500 px cover costs on a television's GPU.** The desk's
  chromium is not that box: the rule — a still filtered layer, the fade on another
  element — is what this design can promise, and the number is a start.
- **§7.6's `media` word is not in a pixel checkpoint.** The lane's `error` step
  proves the `unknown` half end to end — a record the box has not got, the
  sentence, the strip's word, the 4 s fade home — while a body the element
  itself refuses (`media`) is held by `sound.test.js`'s element refusal,
  `cue.js::error_said_of` and `expiry.test.js`'s source cell. A lane run of that
  half wants a corrupt upload, and the corpus does not make one; the words are
  the same kind of fact to the hand, but only one of them is photographed here.
- **§8's own out-of-scope note, since E**: a **pin** whose record will not play
  is a sentence and not an error (fading home would be a loop, §7.6), so a
  broken pin is repaired by a hand pinning something else — there is no
  "this pin is broken" row for a picker to show.
- **Whether a screen's socket survives a television's doze** as a phone's does:
  the cue rides the socket (§2), so a frozen screen misses a cast, and a wake
  that names one device is deliberately not this mode.
- **Slices A — E and G are built.** A — the two rows and the echo —, B — the session
  follows the hand —, C — the two-channel stage, the three lifetimes and the reel —, D —
  names, the home, `pin`/`release`, authority and its expiry — and E — the
  2-minute staleness rule, the stage row's `error` and the 4 s fade home (§2,
  §6, §7.1–§7.6, §7.7): a screen echoes `stage/{device}`, a hand reads it, a
  hand's cast session is followed by the screen with one drift-correcting `seek`,
  a note, an image or a video drawn over the bed is a field of that same echo, a
  screen's home is a pin it returns to and a name that survives its own reload,
  and a screen woken by an old cue or asked for a record it cannot play goes to
  its home and says why. **G — the pairing code — is built too** (§7.9, §6): a
  device with no session and no touchscreen draws six characters and a QR, a
  hand approves them with a signature bound to the screen's own key, and the
  screen collects a login's session; *Forget this screen* takes it back to the
  pose. **And so is discovery** (§7.9.1): a box answers one UDP probe with its
  family's name, its root key and its LAN address — the same facts the record
  hands out — and a fresh install's first screen lists the boxes in the house,
  so the address is picked rather than pasted. It grants nothing: no hand, no
  join. **Not built**: F, local-when-we-can (§7.8), last and optional.
