# Chrome — the serration, the visiting gear, and the machine's poses

> **Status: mostly built** (2026-09-07) — the singleton machine, the
> serration, the transient gear, the tick contract, takeovers, the overlay,
> the narrow curve and the entrance roll-in are in (`Machine.svelte`,
> `Gears.svelte`, `Takeover.svelte`, `Search.svelte`, `@stores/chrome`,
> `@utils/chrome`, `@utils/entrance`); the gear is the status in the plain
> browser too, and nothing else in the shell says status; the search is the
> chrome's. Still open: the narrow train's answer to a jam.

`docs/ui/plan.md` owns the system; `docs/ui/atlas.md` the screens. This doc
is the *seam*: the chrome, the launcher, and the motion between the two.

## The spine: one machine, four poses

One machine, in the shell above `#island`, never unmounts; the chrome, the
launcher, the home hero and the transition are poses of it:

1. **Parked (chrome).** Inside any app: the serration along the top edge
   plus the visiting gear at its island's corner — the top-left by default,
   the right for an island whose registry entry says `corner: "right"`
   (tavla's, whose drawer owns the left edge). The gear *is* the current
   app's gear — same tooth count, same DOM node.
2. **Overlay (launcher).** The machine blooms over the blurred island: the
   frame unfolds from serration to ring (wide) or racks (narrow), the app
   gears fly to their bearings, your gear leads.
3. **Home.** The machine fully unfolded as the island itself, home strips
   around it. **Home has no chrome**: the chrome is the machine seen through
   a slot, and home is the machine.
4. **Diving (transient).** The chosen gear grows to cover the screen — the
   cheap view swap — then recedes into the corner as the parked pose of the
   *new* island. **On home the sheet is withdrawn for the trip**
   (`body[data-dive]`, `shell.scss`): the paper is in front of the machine
   there by design — it is the whole of home's layering — so it is the one
   thing home puts between the eye and the gear, and the dive does not control
   where it is: at whatever offset it happens to stand, its edge, its cards and
   its shadow are what the part of the growing gear below them is behind, until
   the disc is big enough to swallow them (the owner's *not covering the .sheet
   sometimes*). The pose is the shell's (`Shell.svelte` sets it from
   `Machine.dive_from`'s answer and clears it on the landing or the arrival),
   and it takes **nothing but the paper**: no z-order moves, the machine stays
   home's ground right up until it is the screen, and the non-home layering is
   untouched. A takeover may not trade z-orders for the opposite reason — it
   must not bury the machine it is reporting to (§ *and what a takeover does
   instead*) — but a dive *is* the machine, so what it may take is the paper
   that was in front of it.

`Machine.svelte` is the one component and one DOM node for every pose —
parked, opening, open, closing, dive, berthed — so a gear keeps its node
and rolls phase-continuously; `Chrome.svelte` survives only as `/play`'s
parked pose. Outside the island's containment, above it everywhere but
home; the layer is `pointer-events: none` with `auto` links, and home
scrolls the **document** under the pinned machine.

## The chrome: a serration and a visiting gear

One rule decided the shape: a fact you already know wants no pixels, so the
serrated hairline is the whole standing rent. The **frame** — the talebox
element the gears mesh against — is exactly one on screen at a time.

### The anatomy

- **The serration** — a rack whose pitch line sits at the screen's top
  edge, so only the teeth poke down: **~12px tall at the settled pitch,
  full width**, drawn past the visible range so no end shows. The frame's
  parked pose, the one ambient surface every screen keeps; **ok** is the
  app's own hue, **warn/bad** the household's alarm tones.
- **The gear** — the current app's actual gear, centre off-screen past that
  corner, meshing the serration. Teeth come from the registry's
  per-island `teeth` (18–26 today; `BASE_TEETH` 26, clamped 10–64); the
  ring solves the **smallest** count that holds its planets. One tick = one
  tooth pitch = 360/N of rotation (kurji 13.8°, vreji 20°) and one pitch of
  serration travel; pitch, the one scale knob, settled at **15px** — small
  teeth read as noise long before they read as small. The tooth itself is a
  trapezoid backed off `CLEAR` per flank (`core.js`), which is what makes "the
  gear meshes the serration" a measured gap rather than a haircut: no gear
  code reads the tooth's width, so the clearance moves no phase and no tick.

**Which corner** is the island's own: the registry entry's `corner`, left
when it says nothing, `right` for tavla — and `@stores/islands` publishes it
as `body[data-gear-corner]`, the hook the notch classes read. The side
mirrors the *pixels* and nothing else. The gear's seat is the same function
of its absolute x either way, so a visit rolls in from the corner it lives
in, turning the way that roll demands, while the tick keeps the sign it has
on every other screen (see §The tick contract) and the serration's travel is
untouched. Mirroring the *turn* with the picture would leave the gear
skidding sideways on every visit and each tick against the grain.

Teeth may move because they are periodic; text may not — labels ride a
stationary layer (the gear's name on its axle cap). Its three poses:

| pose | what shows | overlap |
|---|---|---|
| **Rest** | a **40px** crescent of the gear's edge down its border — one radius below the serration's pitch line (its right edge on the left corner, its left edge on the right); it seeds the launcher's invisible hitbox | effectively zero |
| **Visit** | on a tick — yours or a member's — it rolls in along the serration to **30px** inside its own edge, turns its whole pitches, lingers, rolls back out (~0.2s) | a beat |
| **Jam** | it rolls in, drops 2–3px out of mesh, stays parked with a visible gap until resolved; then it re-engages, whirrs out the backlog, rolls away | on purpose — an alarm is *supposed* to cost pixels |

The rent of every screen is the serrated hairline; the three states read
without colour; the tap target is self-teaching — the thing that keeps
appearing in that corner is the thing you learn to tap. The corner hitbox
opens the overlay; 6px of serration is no tap target, so home is reached
from the overlay's ring anchor.

### The sound, once

There is **one pill**, not a corner transport. `@comps/SoundPill` is a sound's
whole face — `▶ 〰 3:20` over the sound's own name, faint and woven through the
wave (the owner's sketch) — and it is the *same component* in a chat's band, a
note's embed, a tile, and the shell. Two spellings of a transport would be two
shapes to learn, so there is one, and `@comps/Player`'s strip pose is a thin
view of it.

**The pill's two lines are the room's two channels** (`docs/vidni.md` §7.3): the
loud line is the channel the clock and the transport belong to, the faint line the
channel over it — so a picture on a screen is never drawn as its own name over a
song's seconds. The grammar, the states and the one act the faint line carries are
`docs/ui/rilti.md` §12; the pill keeps one shape, one set of handlers, one clock.

**Where it stands.** In the launcher — the machine's pose with all the household
gears out — it hangs **under the identity card**, in that card's own column and
its own width. The launcher's corner is two facts in that order: *who you are*,
and *what is playing*. In home it stands **under the identity strip too**, as an
island strip of its own in home's `.strips` column: home draws the sound where
home keeps everything else, and what home still has none of is *chrome* — the
machine's corner, the serration and the launcher are not there. It is not in the
parked pose and not over the serration.

**When it is there.** While an item is **held — playing or paused**, because a
pause is an interruption and not a dismissal: hiding it on pause would strand
the position with no control able to resume it. It goes when the item **finishes**
(nothing held is worth showing six seconds after the end) or when it is **let
go**. One tap is play/pause; the wave is a scrub surface of its own; the clock is
a fact, whether it says the length (paused) or the head (playing, scrubbing);
and where the pill has somewhere to go — a record, a viewer — **the pill is the
door**: a press anywhere but the wave and the play button opens it
(`@utils/expand` grows that box into the stage).

The one media element is the shell's (`@stores/sound`); the OS's persistent half
is `navigator.mediaSession` — metadata, an anchored position, and the transport
handlers. **What it draws is the room's** (`@stores/card`): while a screen stands
the card's words are `@stores/bar`'s two lines and its arrows are the bar's own
presses, and a detached hand's card is its own element — one fold, so a phone in
a pocket and the bar in a room cannot say two things about one sound.

**A hidden page is the device's switch, not the crossing's.** The element is
never paused by leaving an island, and it goes on playing when the tab is put
away — unless *this device* says otherwise: **Background sound**, the row on the
account page beside Chat alerts (`@stores/background`), **on by default**. Where
it is off, the element pauses on the way out, keeps its place and the held item
(the pill is still that record, so one tap resumes), and never resumes by
itself: a pause is an interruption the person owns.

### The serration tells

A sound that is **playing** is drawn by the top edge itself, in the channels the
machine has left. Motion is sync and colour is safety, so a sound spends
**shape**: the toothed band's **root line bends** along the record's own
envelope and the tips ride with it — *the tooth is always the same tooth*, its
height untouched, only where it sits moved (`@comps/Serration`,
`@utils/serration`). One path, rebuilt each frame, so the stroke is a true 0.25
module units along the whole bend. The derivative of the envelope is blended
into that shape too (`rate`): a hit dips deeper than its level, a fade lifts
back toward the resting edge.

The one hue it takes is **lent, not spent**, and it is a **turn** rather than a
colour: at each point of the curve the tone leans toward *itself rotated* — the
palette's own lightness and chroma, its hue turned by `turn` (`ink_of`) — by *how
hard the record is changing there*, normalised against that window's own hardest
change so the wash **travels** instead of flushing the whole edge, the most a hard
change may take being the `hue` knob. It is a **field along the edge**, not a
colour for the whole thing: a passage standing still takes none of it (a plateau
has no derivative, which is why the term exists), the teeth that straddle a
strike flush while their flat neighbours keep the tone, and the lean fades out
with the meter rather than snapping. `hue: 0` is the shape alone.

A rotation and not a fixed ink, because a fixed colour cannot be distant from a
hue it has not met: #71 shipped one (`oklch(0.55 0.16 265)`, the audio family's)
and it read on a green door while on **tavla's** 195 it was another blue — at
`hue: 1` the edge went one uniform blue, "the same shit blue". A rotation is a
distant colour on every door and its distance is a number. The mix is `oklch`
(hue interpolates, so every stop is a colour of the palette's chroma; `oklab`
lost chroma along the chord), and **safety is exempt**: in warn/bad the edge takes
no ink at all — the ink is a prop (`Serration`'s `safety`, handed down by
`Chrome.svelte` and `Machine.svelte`, which already know the household's answer)
and not a test of `--tone`, because an amber hairline leaning violet is the one
reading the top edge may not make in trouble.

The shape is **the record's own**: `@stores/peaks` keeps one bucket per instant
of a recording, a window of the clip (ten seconds, by default) is mapped across
the edge with the play head a little in from the left — the edge shows what is
*coming* — and the envelope is smoothed over a width counted **in teeth**, so it
is the same shape at every width and pitch. A **pause holds the shape where the
ear is** and a seek drops it where you went. It only ever dips *down*, and it
tapers to exactly nothing at both ends, so the gear parked in a corner still
meshes the rack it always meshed: no gear code knows the edge bends.

**And a bead stands where the sound is heard** (`hear_bead`): the depth says *how
loud*, and a half disc says *here* — flat side on the rack's own pitch line, dome
over the teeth, at the play head's own place (`lead`), size stated in module
units (`HEAR_R`, ~4px at the settled pitch). It is the **palette's strongest ink**
(`--text-bright`: near-white on the dark doors, near-black on paper), so it reads
on every theme without a second token, and it is drawn **outside** the travelling
group — the teeth slide under the ear, the ear does not slide. Not a control:
nothing about where the record is is pressed on the edge; a seek is the player's.

It is one `requestAnimationFrame` **while there is something to read**, stopping
when the bend has settled flat — a sound nobody has measured (no peaks yet) is
the resting hairline and *no loop at all*. Under `prefers-reduced-motion` there
is **no bend at all**, not a slower one: that audience keeps the straight edge.

Pose hand-offs are not fought: the serration fades out under the rack during a
berth or a launch (`--serr-op`) and the bend rides along invisibly, so nothing
pops when the edge comes back. The numbers were turned at `/play/gears` (below),
and the room draws this same component, so a value tuned there lands verbatim.

### The gear is the status

**A gear is always on screen** — the rest crescent at minimum — and the
machine is the **only** status surface, in every door, the plain browser
included. Sync is its motion, trouble is its jam, identity and safety are
the frame's hue; connection state is its business too: `honesty_status`
does not mute on `watching_socket: false` (a reported drop is a fact
whoever holds the socket), so in a browser the socket *is* the machine's
truth (WEB-1). A lost connection rides the **hue**, not the jam: the jam is
a write that failed, cleared by the next landed write.

Words are the exception, not a surface: the disappearing bottom-left card
(`Notifications.svelte`) carries in-app sentences, and the OS's
notifications the rare events beyond it. Two sentences exist for states
that block everything until a person acts — a failed island import puts
`New version — reload to continue.` with a Reload button where the island
would be (WEB-3), a session refused mid-use tints the frame warn with
`Signed out — log in again` bottom-left (WEB-4). If a fact needs telling,
the machine turns, jams or tints; if it needs *reading*, it arrives as a
card — nothing else spends ambient pixels on status. The family's name
rides it too (F6): home's frame word, each parked gear's title.

### The tick contract

- **Sources.** Local saves and actions, and remote members' changes as
  resource pings over the socket — the same forward pitch, because the gear
  doesn't care whose hand turned it: the chrome is ambient **household
  presence**. Remote ticks are a **knob** (on/off, a shallower visit).
- **Coalescing.** An autosave burst is *one* visit with several pitches,
  never a cuckoo clock; pending pitches cap at ~2–3, consumed by the clock.
- **What clears a jam.** A jam is outstanding until the next write that
  lands, whichever write it is — no island retries the failed write on your
  behalf. The backlog goes with it, ticking as it clears: the catch-up
  whirr, and why `resolved()` says the save it carried "counts, late".
- **Who reports.** Two transports, not one call site per island: `fetchE`
  reports any request whose *method* is a write (`POST`/`PUT`/`PATCH`/
  `DELETE`) — the server's own question, covering every island at once — and
  chunk's socket writes, which no `fetchE` sees. **A write over the socket
  must say `report()`** (the test holds it); a read that must be a POST says
  `quiet: true`. `remote()` is the socket's own ping, never echoed to the
  connection that caused it.
- **Homework doesn't tick.** A remote tick is *someone editing in another
  room*; the box working on its own is nobody. `quiet_resources` prefixes
  refresh the views that asked and tick nothing (kurji declares `media/`;
  tavla `conversations/` — the box's turn pings `conversations/<id>` four times
  a second while she answers, to say *pending grew*, and a gear that never
  stops says nothing. A ping for the bare `conversations` is still news: a
  save, her answer landing, somebody's message) —
  the app declares its own noise, the chrome learns no vocabulary. Meshed
  neighbours alternate, so the tick follows each gear's canonical spin, for
  phase continuity through the dive.

## Overlap: the notch discipline

A shell intrusion islands must lay out around is the camera-notch problem,
and it has the camera-notch answer: the shell declares the intrusion as CSS
variables (`--serration-h`, `--gear-notch-w/h`) and islands consume them
through three classes, in `web/common/optics/styles/index.css` — the whole
vocabulary. A fourth, hand-rolled, is a screen that will drift.

The **corner is the island's**: the decree names the one its registry entry
asks for (`corner`; the left when an entry says nothing, the right for
tavla), and the classes follow it. The numbers never change meaning —
`--gear-notch-w/h` are how far the gear stands off *its own* border — and
`--notch-inset` means "how far from that edge you already stand", so
`.notch-clear` indents from whichever edge the gear is on. The two vertical
classes are the same on either side: a serration is the whole top edge, and
a thing that cannot move sideways still goes below the gear.

| class | for | what it does |
|---|---|---|
| `.serration-pad` | a top surface whose corner on the gear's side is empty | pads `--serration-h` + `--serration-gap` (4px) |
| `.notch-clear` | one line that hits the corner | indents past `--gear-notch-w` plus `--notch-clear-gap` (12px), less `--notch-inset` (how far from that edge you already stand — a centred column owes only the remainder), from the left edge or, under `body[data-gear-corner="right"]`, from the right, and follows the gear out on a visit |
| `.notch-drop` | a thing at the top that can't move sideways: a takeover's header, an editor's first line | pads `--gear-notch-h` (floor `--notch-gap`, 8px), i.e. goes *below* the gear |

`--gear-notch-h` contains the serration, so `.notch-drop` does not stack
with `.serration-pad`; standalone doors have no machine and the fallbacks
make all three a no-op — safe to write unconditionally. **The corner the
island's registry asks for is reserved**, by decree, for the sliver and its
hitbox only: so it dies by decision, not a thousand overlaps.

### …and what a takeover does instead

The above is about **standing furniture** — a breadcrumb, a toolbar, a
heading — which lays out around the machine because the machine is the
room's edge. A **takeover** is not furniture: it replaces the room (chunk's
editor and its search, kurji's lightbox, a drawer, any modal). The notch
discipline is wrong twice — it shifts a screen that had nothing to dodge,
and it leaves the gear on the surface that should be the only thing you can
see or touch.

So a takeover goes **over** the machine, and the machine stands down while
it is up: mount `web/common/comps/Takeover.svelte` inside the block that renders the
surface, and it holds a count in `@stores/chrome` for exactly its own
lifetime; the shell turns that into `body.takeover` and the layers trade.
Nothing else checks the pose — the z-order is the whole gate. The test:
**would you expect the corner gear to be tappable right now?** Yes means
furniture and pays the notch; no means a takeover, which must not *also*
wear a notch class. Standalone doors serve no machine: the chrome degrades
to a static serration + sliver whose tap is a real `app_href` page-load
home.

**A takeover a host mounts inside its own furniture owes that host a layer.**
An island's z-indexes are local to it (`#island` is `contain: layout paint`),
so a room that is mounted *inside a message* — tavla hosting kurji's lightbox
in a chat's media band — is laid out against whatever the chat already
layers over the conversation: the log's day sticky and a message's `⋯` take
the ladder's furniture level, and a room that came in below them hung under
them (the owner's eye, 2026-09-28: the day plate stood at the top of the
lightbox for as long as its five seconds ran). The host gives it the room's
level (`Gallery.svelte`'s `.viewer`) — see §The ladder, next.

## The ladder

**One plane, named levels** — `web/common/optics/styles/water.css`'s `:root`
block, and the only place a level is written as a number. Every surface that
paints over another asks for its level by name; `water.css` is the sheet
every door links (a standalone island page does not load `index.css`), and
`docs/ui/chrome.md` is where the order is argued.

| token | number | who |
|---|---|---|
| `--z-lift` | 1 | a descendant over its own box: a tile's face over its mark, a fence's copy button |
| `--z-furniture` | 3 | what stays put over its own flow: the log's day sticky, a message's gutter `⋯`, a sticky toolbar, kurji's field bar |
| `--z-toast` | 4 | `Notifications.svelte` |
| `--z-veil` | 5 | a drag's veil (`index.scss`'s `.drop-veil`, kurji's `.drop-overlay`) |
| `--z-menu` | 10 | every menu and tooltip: `MsgMenu`, the header's menu, `Effort`, `FieldEditor`'s, kurji's and play's reveals |
| `--z-room` | 20 | a takeover hosted inside the island: the chat's stage (`Gallery.svelte`), kurji's lightbox (`Details.svelte`), the first-paint cover (`preload.css`) |
| `--z-sheet` | 30 | a panel that covers part of the island and holds surfaces of its own: `common/comps/Drawer.svelte`, kurji's phone field drawer |
| `--z-drawer` | 100 | the phone's whole-screen list (`main.tavla`'s drawer) |
| `--z-modal` | 200 | the family's dialog — **and see below; the number is only the fallback** |

**Why the order is that order.** Furniture is the least because it must lose
to anything you can act on. A menu is above a veil because a menu is what
you opened on purpose. A room is above a menu because a takeover replaces
the chat and a menu that outlived the picture it was opened on must not be
painted on the room. A sheet is above a room because it is opened *from*
one. The drawer is the island's whole screen. And a modal is above
*everything the island can express* — because it has to be, and because a
number cannot say so.

### Why the modal outranks a menu, and why that is not a number

A `z-index` is only comparable among siblings of one stacking context. An
island is full of contexts that exist for good reasons (`main.tavla
.chat-area`'s `isolation`, a `.log` scroller, a sticky header), so **a picker
mounted by a composer is not in the same plane as a menu mounted by the app
root**. No number on the picker can win that comparison: it is measured
against the composer's siblings, not against the menu. Tavla's media picker
and its message menu were exactly this pair (the owner's screenshot,
2026-11-05: *the … from messages is showing in media picker*): the menu said
`z-index: 40` at the island's root, and the picker had no level at all.

So the modal does not take a level; it takes the **top layer**. A
`<dialog>` opened with `showModal()` (what `web/common/comps/Modal.svelte`
is) is painted above every stacking context on the page, in every browser
of this house's baseline — nothing a caller, an island or a future
`z-index: 9999` does can land on it. That is the whole contract, and it is
structural: `--z-modal` is only what a browser without `showModal()` falls
back to.

The costs are real and are the reason the rule is written here rather than
implied: a modal dialog makes the rest of the document **inert** (it was
`aria-modal` by decree before; now it is true), so a caller's control can no
longer be lifted above a dialog (`apps/chunk/pages/Edit.svelte`'s X used to
be: each embedded surface now draws its own close). Escape closes the
**top-most** dialog only (`cancel`), which is what makes `Confirm` over a
modal behave. And a menu cannot be a popover for the same reason the modal
is: it would be in the top layer too, and a menu opened before a picker
would then paint over the picker's dim — so menus stay on the ladder, in the
island's plane, and lose to the top layer by construction.

**The chrome is not on this ladder.** `#chrome` is a sibling of `#island`
and outside its `contain: layout paint` (shell.scss), so its own levels
(5 the chrome, 10 the veil/search, 11 the raised machine and its field, 12
the crossing cover) are a *higher* wall with its own order, and an island
that read them would be reading someone else's ladder. Islands lay out
under the wall.

Search is the standing example: `Search.svelte` goes over the machine and
berths it while it is up; `docs/ui/plan.md` owns its scoping and keys.

The other is **kurji's lightbox**, and it is the case the berth was built for
— a viewer is where renames and shares land, so its gear must stay on screen.
On a desk it names the **top-right, 100px in from the corner** (the owner's
ruling, 2026-09-28): the stage keeps one control in its own corner — the `✕`
you have to hit — so the gear stands on the inspector's black column beside the
picture instead, a half-disc down from the top border, and the column's first
line clears it. No band is reserved for either: the `✕` is a bare disc over the
picture's corner, so the picture still grows into the top of the screen. On a
phone the `✕` rides with the picture at the top and a sheet comes up from the
bottom, so the lightbox keeps the house default — the bottom border, centred
(`Details.svelte`'s `berth`).

## Home is the machine unfolded

No chrome on home. The bar's old jobs, each landing natively:

| Chrome job | Where it lands on home |
|---|---|
| Switcher + wordmark | The machine *is* the switcher; the name is already etched on the rim |
| Safety hue | The frame's hue: **ok** the app's, **warn/bad** the household's |
| Sync tick / jam | Per-gear, on the machine |
| Identity | The `Identity.svelte` card — Settings and the search's magnifier inside it, so search is one tap from any island |
| Search | The chrome's overlay — Ctrl-K, or the magnifier in the identity card |

**Per-gear state on the machine:** an app with unsaved or conflicted work
shows as *its gear disengaged* — retracted off its bearing, off-pitch,
still — while the rest turn. Home then answers **is everything saved,
everywhere** at a glance, with zero new vocabulary; the trap is that the
reduced-motion frame is already frozen, so stillness alone can never be the
signal.

The disengage is free on the ring — every planet falls into the hole — but
not always on the train: a gear hemmed in by a rack on each side has no
*short* way out, and `retract` reports `d = 0` rather than inventing a
direction (`gears.test.js`). So narrow may have to answer with the machine's
stop; the overlay's curve escapes it because it *leaves* its rack
(`gears.test.js` holds both). Home's narrow pose is still the two-rack
train — the ring unrolled.

**Both stops are coasts, and stopping means stopping the clock**
(`clutch.js`): the machine's stop turns its own time down over two teeth and
leaves it stopped, so letting go starts it where it stood. Coming back is
mesh math, not an ease — a whole tooth of lag is no lag, so the bite lands
on the nearest tooth and pays the difference by turning a few percent
faster or slower on the way in, where the gear has room.

## The overlay

**The ring is an anchor.** This reverses `docs/ui/plan.md`'s struck-through ban,
whose reason — the overlay could not get you home — is dissolved rather
than argued with: the ring is already labelled and state-truthful.

- **Opening:** tap the corner. The frame is conserved — the serration fades
  as the ring blooms (wide) or slides to become a rack (narrow) — and your
  gear rolls out of the corner and leads, first in, phase-continuous.
- **Your gear is the driver:** the solver holds at any β, so the overlay's
  β is solved *from your gear's current phase*; everything else lands
  relative to you.
- **Background:** faint blur + the *island's* hue tint, not talebox's; only
  its right rack stays talebox-coloured.
- **Overlay → home is not a navigation:** tap the ring and the machine is
  already on screen — the blur resolves into the home background, the
  strips fade in; the machine *settles*.
- **Back closes it** — one history state pushed on open, the launcher's
  contract; miserable retrofitted, so it ships with it. The bar's on-demand
  jobs land here too: the identity card in the top corner, and search with it
  — the card's magnifier opens `Search.svelte`, a takeover. It used to be two
  controls (the card beside a search field of its own); the field went, because
  the card grew the button, and the corner is one control now.
- **A move closes it.** The pose belongs to the page it was opened over, so a
  door taken from inside the launcher — the card's Settings, a gear, the frame
  — closes it as the URL moves under it (`shell.js`'s `move` announces,
  `Shell.svelte` closes). Announced and never edited into history, because the
  entry the launcher pushed keeps its flag: Back from wherever the door landed
  brings the launcher back, the dive's contract, one door over. Without it the
  pose outlived the page — a settings island arrived wearing the gears.

## The entrance — rolling in from the mesh math

The solver's central property is an animation contract, not just a layout
one: the planet phase is a closed-form function of position along the mesh
(`solve_ring`), so a planet travelling from one bearing to another has a
*known* rotation at every point of the trip. That is **rolling without
slipping** — the roll's angular velocity is the Willis ratio with the ring
held, 1.7–2.7× the resting spin. "Speeds up, then settles" *is the gear
ratio*, nothing tuned by eye; `gears.test.js` proves the outlines never
touch.

- **δ is the one free parameter** — 1.6 rad of the planet's own turn
  (`web/common/utils/entrance/schedule.js`'s `SWEEP`), a constant rather
  than a knob: the tuning surface is tempo only.
- **Free flight is free.** Before contact nothing is meshing, so the gear
  carries its spin and arrives phase-correct by rolling the last stretch.
- **The narrow shape is solved, not drawn** (`solve_curve`): one rack down
  the right edge — the thumb's — your gear at its bottom-right as the
  **head**, the rest strung along a curve to the top-left. The head is a
  *seat*, not a position: it is the island you are in, and only it meshes
  the driver. Adding an island draws smaller gears — the bargain the ring
  already makes when its count widens.
- **Racks never enter** — an entering rack is a large moving path with no
  natural start; the serration is *already there*, and overlay racks slide.

### One clock, and the bug not to re-create

Every motion — entrance, dive, visit — is a pure function of one progress
value advanced by the *same* rAF tick as `--phi`, never a parallel CSS
animation: one piece of infrastructure, the roll slaved to the same reading
and priced against the machine's phase at its own start.

**Motion on the first solve is a bug.** Gears flying in on every load was a
measured solve read as a fly-in; the first placement is a cut, every one
after it a glide, and an intentional entrance is triggered by *the overlay
opening*, never by the first solve.

`prefers-reduced-motion`: the machine is already frozen at a solved, meshed
frame — the entrance crossfades, the visit crossfades sliver ↔ half-gear,
the jam is already static.

## Not a physics engine

What exists is a *closed-form kinematic solver* — positions, phases, speeds
and rack travel, analytic from one integer per gear, and proved by the
**measured clearance** between every meshing pair rather than by "these two
outlines do not overlap": teeth that interlock are supposed to come close, so
the number is the evidence and the floor is the assertion (`mesh_oracle`'s
`clearance`, `gears.test.js`). A physics engine would lose determinism
(integrated state is path-dependent, so nothing for `gears.test.js` to assert),
the one clock (an integrator's history is a second clock), and correctness
(teeth would interpenetrate at some ratio on someone's phone): the problem is
*scheduling*, not dynamics.

## The playground

The one animation that wracked brains — work and trouble without crowding
the eyes — was settled at `/play`, not in argument: scene 1 mounts the
chrome with its knobs (pitch, visit depth, linger, tick duration,
coalescing cap, disengage gap, safety states, reduced motion) plus **Save**
and **Fail**; scene 2 mounts the machine (disengage vs. whole-machine stop,
the train's half-stop, the frozen frame).

**Scene 2 is the serration's bend** — the newest thing this gate exists for
(the owner: *we're to build a play section /play/gears for the serration so its
look can be tuned*). It mounts `@comps/Serration`, the component every door
draws, with knobs for the window of the clip mapped across the edge, the lead,
the amplitude, the smoothing width **in teeth**, the taper, the level→depth
curve and the attack/release/settle — plus a **fake level** (a synthetic record,
or a real one's peaks fetched by id) so the bend can be watched with no sound
playing at all, a reduced-motion switch, and a loupe at 3× because the bend is
three pixels on a nine-pixel hairline. Its readout prints `SWELL` as
`@utils/serration` spells it: paste it in and the shipped serration changes by
exactly what the room shows.

It also prints **what a frame costs** — the component clocks its own path
rebuild plus `setAttribute`, and the room shows the mean and the worst frame
over the last 120. That number is the point of the machinery being one string
and one write: on a 700px edge (47 teeth, ~8.6KB of `d`) it measures ~0.3ms a
frame, and a 1400px one is still under a millisecond.

The numbers that landed there: window 10s, lead 0.05, amp 0.35, smooth 9 teeth,
taper 0.08, curve `soft`, attack 0.07s, release 0.2s, settle 0.45s.

**Scene 1's knobs** were turned by a person and landed in `@utils/chrome`: pitch
15, sliver 40, visit depth 30, roll 0.2s — the values that moved got bigger, the
one that shrank was time. The playground stays until its second finding is
answered: the train often cannot disengage at all, so narrow may have to answer
a jam with the stop — the question `escape.js` leaves here.

## Relocations

- **Download my data → the account page.** From home to `Account.svelte`'s
  "Your data" — the exit hatch is still a right, and the room that holds the
  rest of what is yours is where it belongs. `download` is honoured in the
  path shape and ignored cross-origin; `app_href` handles the chunk endpoint
  on an auth page. One `docs/ui/plan.md` sentence ("one tap from home") was the
  right's expression, not the right.
- **The family list and the reach line → the account page.** The families
  this install holds rode the identity card, and "which road reaches this
  box" was a strip on home. Neither is about arriving: the card is identity
  — face, standing, the gear, the search — and the road is a fact about the
  box, so both sit behind the gear (`Account.svelte`), with the list's `Add a
  family` key and `@utils/reach`'s one sentence.
- **Safety: ambient everywhere, detail in auth.** The frame's hue *is* the
  safety channel on every screen, the ring's hue the same on home: the frame
  is always present, so safety is never absent, and the day it turns amber
  it turns amber *everywhere*. Detail links to the fed map in auth — never
  embedded. The home strip's fate (fold, shrink, or keep) is **open** and
  low-stakes, a member's question.

## Link hygiene on the gears

Symptom: Chromium paints a visited gear black; underlines appear.
`Gears.svelte` emits `<a class="app">`, and water.css's unqualified `a`
reaches inside SVG. The likely mechanism (**unverified in a browser**): the
visited-link pass drops custom properties, `fill`/`stroke` are on its
allowed list, and every machine paint goes through `var()` — so use the
literal-then-var pattern:

```css
.app, .app:visited { color: inherit; text-decoration: none; }
/* literal first, so the visited pass has something that survives */
.app .gear path { fill: #fff; fill: var(--background); }
```

`Rack.svelte`, `Frame.svelte` and `Gears.svelte` carry it; confirm by
setting one literal and clicking a gear.
