# Chrome — the serration, the visiting gear, and the machine's poses

> **Status: mostly built** (2026-09-07) — see the route table under
> "Implementation notes": the singleton machine, serration, transient gear,
> tick contract, takeovers, overlay, the narrow curve and the entrance
> roll-in are in (`web/common/comps/{Machine,Gears,Takeover}.svelte` —
> `Machine.svelte` is the shell's chrome, every pose in one DOM node, and
> `Chrome.svelte` survives only as the `/play` playground's parked pose —
> `@stores/chrome`, `@utils/chrome`, `@utils/entrance`), and since
> 2026-09-07 the gear is the status in the plain browser too — connection
> state and a signed-out session reach the frame's hue, and nothing else
> in the shell says status ("The gear is the status" below) — and the
> search is the chrome's ("Search" below: Ctrl-F, or the launcher's
> field, `Search.svelte`). Still open
> are the recency store, the viewBox tween, and `beacon.free_bytes` (the
> wire field exists, nothing fills it).

`docs/ui/plan.md` owns the system and `docs/ui/interiors.md` owns the
inside of each island. This doc is the *seam* between them: the chrome
that wraps every island, the launcher you reach from it, and the motion
that gets you between the two.

This is the second major revision. The first costed the chrome bar and
proposed replacements; a design session then converged on something
stronger, and this rewrite records it. Decisions made in that session
are marked **decided**; things the playground must settle are marked
**knob**; genuinely open questions are marked **open**. Search, which
the first revision deferred, is built — "Search" below.

## The vocabulary

- **Chrome rent.** Persistent furniture is paid by every island on
  every screen, forever. The old bar charged ~51px (7.6% of a 667px
  phone). The design below charges a serrated hairline.
- **Ambient vs. on-demand.** A fact you must be able to *check* wants
  a place; a fact you already know wants no pixels. "Everything is
  saved" is the default fact of your life in this app — it deserves
  zero pixels. This one sentence is what dissolved the chrome.
- **The frame.** The talebox element the app gears mesh against: the
  ring in the wide machine, the racks in the narrow one, the serration
  in the parked chrome. Exactly one frame element is on screen at a
  time; transitions conserve it.
- **Two channels.** Motion is the *sync* channel (this app's work,
  carried by the gear). Hue is the *identity + safety* channel (carried by
  the frame): the serration's **ok** state takes the app's own hue, and
  **warn/bad** override it with the household's alarm tones. They live on
  different elements and different physical properties, so the two greens
  can never be confused.
- **The visit.** The gear rolls into view when something happens,
  ticks, and rolls back out. Presence is the signal.
- **Tick.** One save (or one remote member's save) = the gear turns by
  an integer number of tooth pitches. Integer, so the teeth end every
  tick in a state identical to rest — motion is visible during the
  event and invisible after.
- **Jam = disengage.** The broken state is a gear dropped 2–3px out of
  mesh, parked, with a visible gap. Statically readable, so it is also
  the reduced-motion answer. "Frozen mid-pitch" is only the *moment*
  of jamming, never the resting form (a periodic rack frozen mid-pitch
  looks identical to one at rest — there is nothing to be off-register
  against).
- **Phase debt / rolling in.** A gear moved to a new position owes
  rotation; a gear that arrives by rolling along its final mesh has no
  debt at contact. Its acceleration is the constraint, not an easing
  curve.
- **One clock.** Every motion is a pure function of a progress value
  advanced by the one rAF loop (`interiors.md:277-278`). Restated
  because most of this doc is animation.
- **The cheat family.** Teeth are periodic; text is not. Wherever text
  rides a moving toothed element, the teeth move and the text sits on
  a stationary layer styled as part of the assembly. Three members:
  the integer-pitch tick, the etched face plate, the gear's axle cap.

## The spine: one machine, four poses — decided

There is exactly one machine, it lives in the shell above `#island`,
and it never unmounts. What used to be "the chrome", "the launcher",
"the home hero" and "the transition" are poses of it:

1. **Parked (chrome).** Inside any app: the serration along the top
   edge plus the transient gear at the top-left corner. The gear *is*
   the current app's gear — same tooth count, same DOM node.
2. **Overlay (launcher).** The machine blooms over the blurred island:
   the frame unfolds from serration to ring (wide) or racks (narrow),
   the app gears fly to their bearings, your gear leads.
3. **Home.** The machine fully unfolded as the island itself, with the
   home strips around it. **Home has no chrome** — the chrome is the
   machine seen through a slot, and home is the machine, so a chrome
   there would be a duplicate slice of a thing already on screen.
4. **Diving (transient).** The chosen gear grows to cover the screen —
   the cheap view swap — then recedes into the corner as the parked
   pose of the *new* island.

Architectural consequence: `Gears.svelte` moves out of the home island
and up into the shell. The keyed `{#each}` (`Gears.svelte:421`) means
a gear's DOM node survives every pose change — which is the whole
point. The risk to watch: `shell.scss:54-59` sets
`contain: layout paint` on `#island` so island furniture lands inside
it; the machine must live *outside* that containment, above the
islands. If a stacking-context bug lives anywhere, it lives here.

**Built, and what the layer turned out to demand.** `#chrome` is a
fixed layer and a *sibling* of `#island` — containment only reaches
descendants, so that is the whole answer to the seam. Two things were
not obvious until it was on screen:

- **The machine is above the island in every pose but home — and home's
  island rides over it.** On home the machine is the ground: the strips
  are a sheet that scrolling pulls up *over* it — the sheet moves, the
  machine never does, and the scroll ends with the machine covered
  rather than with the strips read through a set of turning gears.

  A machine *permanently* behind the island was refused once, rightly:
  gears behind an island cannot be tapped unless the island goes
  transparent to the pointer, and an island transparent to the pointer
  hands every wheel and swipe over the machine to a layer with nothing
  to scroll. Both halves are answered by moving the *scroll*, not the
  layers: home scrolls the **document** (every other pose keeps the
  body's `overflow: hidden`), so a wheel or a swipe over a gear is the
  page's own gesture — a gear is a fixed layer *of the scrolling
  document*, and a fixed layer is in the chain. The island is
  `pointer-events: none` with the sheet opting back in, so the band
  above the sheet is the machine's: a tap there is a gear's, as it is
  at rest.

  What keeps the layering honest is that `#chrome` has **no box of its
  own** on home — `position: static` *and* `z-index: auto`, since a flex
  item answers even from static — because a `fixed` (or `sticky`) host,
  z or no z, is a stacking context, and one that closed its children in
  would put the hero and the dive's disc on the same side of the sheet.
  Box-less, each part lands in the root at the z it asked for and pins
  itself — the hero's box is the one that still says `fixed` — so a
  crossing is hidden, a dive from any gear the sheet hasn't reached
  covers it on the way, and the machine's own flight plays over the
  sheet it crosses (`Gears.svelte`, `.above`).
- **`pointer-events` is the discipline that makes an overlaying machine
  survivable.** The layer is `none`; its links and buttons are `auto`.
  Without that the serration's invisible box eats the island's top
  edge — exactly the crowding the notch discipline exists to prevent.

The pose swap was a **cut** between two components (`Chrome.svelte`
parked, `Gears.svelte` on home), so a gear did *not* keep its DOM node
across the change — the dive's precondition. The shell mounts
`Machine.svelte` instead now (noted 2026-09-07): one component, one DOM
node for every pose — parked, opening, open, closing, dive, berthed —
with the gear rolling between them phase-continuous; `Chrome.svelte`
survives only under `/play`. What the singleton buys is unchanged: one
machine, in the shell, that no island can unmount.

This is also the brief's own first instinct, recovered: "one gear that
morphs into different slepau and is persistent in the entire app."

## The chrome: a serration and a visiting gear — decided

### Why not the things we tried first

The route matters, because each dead end left a constraint behind:

- **The bar** (built today, `Shell.svelte:29-54`): ~51px of rent with
  half the tenants never moved in (`plan.md:50` promised five, two are
  built). Dead on rent alone.
- **A single zoomed gear as a flat strip:** an app gear has 18–26
  teeth (below), so "nearly linear" means showing ~1/10 of its
  circumference — *one tooth* spanning the bar. A gear cannot be both
  itself and a strip.
- **A ring fragment as the strip:** the ring is ~70 teeth with today's
  four apps, and the sag of a strip of t ring teeth over a 400px chord
  is (w/2)·tan(span/4):

  | ring teeth shown | arc span | sag |
  |---|---|---|
  | 2 | 10° | ~9px |
  | 6 | 31° | ~27px |
  | 10 | 51° | ~45px |

  Flat means two teeth. The ring can't donate linearity either.
- **A rack strip + a hanging gear:** the rack *is* linear (a gear of
  infinite radius, `gears.js:62-66`), but rack-and-gear mesh at a
  point, so the gear hangs below the strip by its full diameter — a
  66–100px pendant. Rejected as two objects in a trench coat.

The resolution keeps the rack's honesty and kills the pendant with
edge-cropping — both elements are mostly *outside the screen*:

### The anatomy

- **The serration** — a horizontal rack whose pitch line sits at the
  screen's top edge, so only the teeth poke down: **~12px tall at the
  settled pitch, full width** (it is `DED + ADD = 1.9` modules, so it
  scales with the one scale knob). It is the frame's parked pose and the
  one ambient surface every screen keeps. It carries safety: **warn/bad**
  are the household's alarm colours, and **ok** is themed to the app's own
  hue (the tilt this island took) — so the colour along the top edge is
  the colour you're in when all is well, and the one thing that overrides
  it is trouble. Tooth translation machinery exists (`--phi`,
  `Gears.svelte:537-541`); racks are drawn past the visible range so no
  end ever shows (`gears.js:62-66`).
- **The gear** — the current app's actual gear, center off-screen past
  the top-left corner, meshing the serration. Its rest, visit and jam
  poses are below. Seat-phase equations for a gear on a rack exist
  (`wind`, `gears.js:522-524`); rolling along the rack is phase-exact
  by construction.

Real tooth counts (`BASE_TEETH = 26`, clamped 10–64,
`Gears.svelte:76-85`, `:150-153`; sizes hardcoded at
`Home.svelte:89-104`): **vreji 18, auth 20, chunk 24, kurji 26**.
Ring: `ring_teeth` (`gears.js:88-98`) floors at 55 and planet spacing
pushes it to **≈70**. Pixel sizes at radius = N·pitch/2π:

| tooth pitch | serration | vreji 18t (r / half-gear) | kurji 26t (r / half-gear) |
|---|---|---|---|
| 10px | ~6px | 29px / 29×57px | 41px / 41×83px |
| 14px | ~8px | 40px / 40×80px | 58px / 58×116px |
| **15px — settled** | **~9px** | **43px / 43×86px** | **62px / 62×124px** |

One tick = one pitch = 360/N of rotation (kurji 13.8°, vreji 20°) and
one pitch of serration travel. Pitch was the one scale **knob** and it
settled at **15px**, near the top of the 8–16px this doc guessed at.
Small teeth read as noise
long before they read as small; 8px is the floor in the sense that
nothing below it is a tooth, not in the sense that anything near it was
wanted.

### The transient gear — decided

The gear's presence is the signal. Three poses:

- **Rest:** a **40px** crescent of the gear's right edge down the left
  border — its centre is off-screen, one radius below the serration's
  pitch line, so this is a tall thin sliver (~140px) and not a nub at
  the corner. Overlap: effectively zero, since it hugs an edge no
  island writes into. It seeds a generous invisible hitbox — the
  launcher affordance.
- **Visit:** on a tick — yours or a household member's — the gear
  **rolls in along the serration** to **30px** inside the left edge,
  far enough that the mesh contact point is comfortably on-screen
  (decided: contact must be visible in the visit pose), turns its
  pitch(es), lingers a beat, rolls back out. The trip is ~72–78px and
  takes **0.2s**. Rolling without slipping; the rack equation gives the
  rotation at every x.
- **Jam:** it rolls in, drops 2–3px out of mesh, and **stays parked**
  — half-gear, visible gap, squatting on the corner until resolved.
  Here overlap is *correct*: an alarm is supposed to cost pixels.
  Resolve → re-engage, catch-up whirr through the backlog, roll away.

What this buys: the permanent rent of the entire chrome is one
serrated hairline; the three states are unmistakable without reading
color (resting sliver = all well, visiting = working, parked-with-gap =
needs you); and the tap target is **self-teaching** — the thing that
keeps appearing in that corner is the thing you learn to tap.

Costs, named: the launcher affordance is a sliver, not a button —
mitigated by the constant self-teaching, watched with real household
members (**open**, but shipped this way first). Visit linger duration
is a **knob**: too brief reads as flicker, too long re-creates
furniture.

Tap contract: the corner hitbox opens the overlay. The
tap-the-serration-goes-home idea is dropped — 6px is not a target;
home is one tap inside the overlay via the ring anchor.

### The gear is the status — decided (2026-09-06), built (2026-09-07)

Ratified by the owner, said once so no doc re-asks it: **a gear is
always on screen** — the rest crescent at minimum, at whatever size
the pose grants — **and the machine is the only status surface**, in
every door, the plain browser included. Sync is its motion, trouble is
its jam, identity and safety are the frame's hue — and connection
state is its business like everything else: `honesty_status` does not
mute on `watching_socket: false` (a reported drop is a fact whoever
holds the socket — the shell holds none, its islands do), so in a
browser the socket *is* the machine's truth (the robustness review's
WEB-1). A lost connection rides the **hue**, not the jam: it is a
standing state, and the jam is a write that failed — which the next
landed write clears, a thing no connection does. Nothing else may
spend ambient pixels on status — no badges, no pills, no per-island
status bars, no launcher-only words; the launcher's honesty line is
gone. Words are the exception, not a surface: the disappearing
bottom-left card (`Notifications.svelte`) carries in-app sentences,
the OS's app notifications carry the rare events that strictly need
words outside it — few by design, promise 16 budgets them — and two
sentences exist for the states that block everything until a person
acts: a failed island import (a deploy invalidated this tab's chunks,
or you're offline) puts `New version — reload to continue.` with a
Reload button where the island would be, under the same cover flow,
never a bare slab (WEB-3); and a session home refused mid-use (a
socket that keeps being refused before it opens asks `/auth/user`
once — WEB-4) tints the frame warn and puts `Signed out — log in
again` bottom-left, where the cards live, as the one act — the
reconnect loop stops until the sign-in, or until the page wakes into
a session restored elsewhere. If a fact needs telling, it turns, jams
or tints the machine; if it needs *reading*, it arrives as a card.

The family's spoken name is part of identity, so it rides the one status
surface (F6, 2026-09-11): home's frame word and each island's parked-gear
title — never a second pill or badge.

### The tick contract — decided, and wired

- **Sources.** Local saves/actions, and remote members' changes
  arriving as resource pings over the socket. A remote tick is the
  same forward pitch — the gear doesn't care whose hand turned the
  machine. This makes the chrome ambient **household presence**:
  someone editing in another room = your gear pays a little visit. No
  presence feature, no avatars. Remote ticks are a **knob** (on/off,
  and possibly a shallower visit) in case heavy co-editing gets noisy.
- **Coalescing.** An autosave burst is *one* visit with several
  pitches, never a gear popping in and out like a cuckoo clock. A tick
  in flight absorbs new events; pending pitches cap at ~2–3; speed
  caps. One counter, consumed by the one clock.
- **What clears a jam — built.** A jam is outstanding until something
  clears it, and the write that failed is gone: no island retries it on
  your behalf. So the thing that proves the trouble is over is **the
  next write that lands**, whichever write it is. One does, and the
  backlog goes with it, ticking as it clears — that is the catch-up
  whirr, and it is why `resolved()` says the save it was carrying
  "counts, late". Insisting on the *original* write would leave the
  gear squatting over a draft the person has moved on from.
- **Who reports — built, and not where this doc guessed.** The route
  below said "one call site per island", which would have been four
  contracts to keep and four to forget. There are two, because there
  are two transports: **`fetchE`** reports any request whose method is
  a write (`POST`/`PUT`/`PATCH`/`DELETE`), which is the same question
  the server answers and covers every island at once, including ones
  not written yet; and **chunk's socket writes** — the field editor's
  save and the conflicts page's keep — which are the writes no
  `fetchE` reports for. A read that must be a POST because it
  carries a body — chunk's search — says `quiet: true` at the call
  site. `remote()` is the socket's own: a bare `{resource}` ping, which
  the server already declines to echo to the connection that caused it
  (`SocketCtx::own_ids`), so your own save can never tick twice.
- **Homework doesn't tick — built.** A remote tick is *someone editing
  in another room*, and the box working on its own is nobody. kurji
  pings `media/<id>` when a derive task finishes a webp and when a
  probe reads a file's metadata: ingest a thousand photos and that is a
  thousand pitches about work no person did — the gear turning for
  eight minutes, which reads as stuck rather than ambient. So a socket
  carries `quiet_resources`, prefixes whose pings refresh the views
  that asked for them and tick nothing (kurji declares `media/`). Same
  idea as `quiet: true` on a read that must be a POST, and the same
  rule: the app declares its own noise, the chrome learns no app's
  vocabulary.
- **Direction.** Meshed neighbours alternate, so each gear has a
  canonical spin; the chrome tick matches it for phase continuity
  through the dive. Some apps tick left, some right — charm, not bug,
  and one more reason the jam is the disengage rather than a
  back-tick (a "backwards = error" reading can't survive per-app
  direction).
- **Failure.** Jam = disengage, as above. The needed events from the
  islands: *action fired / landed / failed / resolved*. This is a
  small shared store in `web/common` next to `SocketDB` — islands
  report, the shell renders. New plumbing, deliberately tiny.

### The cheat family — decided

Anything textual near moving teeth sits on a stationary layer:

- The serration's etched face (if it ever carries a word) does not
  translate with the teeth.
- The gear's graffiti label sits on a **stationary axle cap** — teeth
  ring turns around it. Otherwise 13.8° per tick leaves the app's name
  tilted essentially always.

Teeth may move because they are periodic; text may not because it
isn't. That's the whole rule.

## Overlap: the notch discipline — decided

A shell intrusion that islands must lay out around is the camera-notch
problem, and it has the camera-notch answer:

- The shell declares the intrusion as CSS variables —
  `--serration-h`, `--gear-notch-w/h` — and islands consume them.
  Not one at a time, though: three classes in
  `web/common/optics/styles/index.css` are the whole vocabulary, and an island
  that hand-rolls a fourth is a screen that will drift.

  | class | for | what it does |
  |---|---|---|
  | `.serration-pad` | a top surface whose left corner is empty | pads `--serration-h` + `--serration-gap` (4px) |
  | `.notch-clear` | one line that hits the corner | indents past `--gear-notch-w` plus `--notch-clear-gap` (12px), less `--notch-inset` (how far from the viewport's left edge you already stand — centered columns owe only the remainder), and follows the gear out on a visit |
  | `.notch-drop` | a top-left thing that can't move sideways: a takeover's header, an editor's first line | pads `--gear-notch-h` (floor `--notch-gap`, 8px), i.e. goes *below* the gear |

  `--gear-notch-h` contains the serration, so `.notch-drop` does not
  stack with `.serration-pad`. Standalone doors have no machine: the
  vars don't exist and the fallbacks make all three a no-op, which is
  why they are safe to write unconditionally.
- The **top-left corner is reserved**, by decree, for the sliver and
  its hitbox only. Written here so it dies by decision, not by a
  thousand overlaps. The old inventory of corner tenants
  (`shell.scss:33-37`: chunk's breadcrumb, search bar, drawer, FABs)
  is why the reservation must be explicit.
- The visit and the jam overlap content *on purpose* — the visit for
  a beat, the jam because it is an alarm. Nothing permanent is bigger
  than a hairline.

### …and what a takeover does instead — decided

All of the above is about an island's **standing furniture**: a
breadcrumb, a toolbar, a heading. Furniture lays out around the machine
because the machine is the room's edge and the furniture is in the room.

A **takeover** is not furniture — it replaces the room. Chunk's editor
and its search, kurji's lightbox, a drawer, any modal. For those the
notch discipline is the wrong answer twice: it shifts a screen that had
nothing to dodge, and it still leaves the gear painted on top of the one
surface that is supposed to be the only thing you can see or touch.

So a takeover goes **over** the machine, and the machine stands down for
as long as it is up. It cannot do that by asking for a z-index —
`#island` is a stacking context (`contain: layout paint`), so nothing an
island draws can rise above `#chrome` on its own. It says so instead:
mount `@comps/Takeover.svelte` inside the block that renders the
surface, which holds a count in `takeovers$` (`@stores/chrome`) for
exactly its own lifetime; `Shell.svelte` turns that into `body.takeover`
and `shell.scss` trades the layers.

The z-order is the whole gate, so nothing checks the machine's pose: the
parked layer (3) goes under the island (4), while the launcher's veil
(10), the raised machine (11) and a crossing's cover (12) stay over it.

The test, for a surface that isn't obviously one or the other: **would
you expect the corner gear to be tappable right now?** If yes it is
furniture and pays the notch. If no it is a takeover and says so.

A takeover must not *also* wear a notch class — the vars keep reporting
a gear that is no longer in front of anything, so it would pad against
nothing.

Standalone doors (an app served without the shell): no machine, the
chrome degrades to a static serration + sliver whose tap is a real
`app_href` page-load home. One line so nobody "fixes" it later.

## Home is the machine unfolded — decided

No chrome on home. The audit of the bar's old jobs, each landing
natively:

| Chrome job | Where it lands on home |
|---|---|
| Switcher handle | Redundant — the machine *is* the switcher |
| Wordmark | Already etched on the ring's rim / the racks (`Gears.svelte:387-396`, `:246-250`) |
| Safety hue | The serration carries it: **ok** is themed to the app's hue, **warn/bad** override with the household's alarm tones; the home ring can still take a safety tone (`Gears.svelte`'s `safety` prop, wired in `/play`) |
| Sync tick / jam | Per-gear, on the machine (below) |
| Identity | The family line strip — you are one of the members on it; tapping yourself goes to account. Identity through belonging, not a badge in a corner |
| Search | The chrome's overlay — Ctrl-F anywhere, or the field the launcher shows ("Search" below) |

**As built (SHELL-2, 2026-09-21):** identity landed as the *first* strip,
and as the whole `Identity.svelte` card rather than a name on the family
line — because Settings and **Sign out** live inside it. So the way out
is one component, mounted on home, in the launcher beside its search
field (`Shell.svelte`), and on the standalone doors' drawers, and there
is exactly one answer to "how do I get out". Account's sessions row
also carries a labelled "Sign out" (`Account.svelte:399`, moved there
by `1da19815`) beside "Sign out everywhere" — the deliberate way out,
one island deep; the card's key is the quick one, two taps from
wherever you are. Folding the card into the family line is still the
nicer end state; it needs the way out to live somewhere the line can
reach first.

**Per-gear state on the machine:** the jam vocabulary scales up. An
app with unsaved/conflicted work shows as *its gear disengaged* —
retracted off its bearing, off-pitch, still — while the rest turn.
Home then answers "is everything saved, everywhere" at a glance with
zero new vocabulary. Two variants to feel out (**knob**, leaning
disengage):

- **Stop the machine:** in a real mesh one jammed gear stops
  everything. Honest, dramatic, possibly too alarming for one unsaved
  draft.
- **Disengage:** the jammed gear drops out of mesh; the rest keep
  turning. In the *train* layout a disengaged gear breaks the chain
  and downstream gears honestly stop — accept it; a half-stopped train
  reads "something upstream is stuck" and is layout-truthful. It does
  make narrow louder than wide for the same state.

The trap either way: **the reduced-motion frame is already a frozen
machine** (`Gears.svelte:195-197`, `:570-584`). Stillness alone can
never be the signal; the retraction/off-pitch geometry has to carry
it, with stillness as reinforcement only. The disengage satisfies this
by construction.

**Both stops are coasts, and stopping means stopping the clock —
built** (`gears/clutch.js`). Neither is an event: a wheel does not
hit a wall. The machine's stop turns its own time down over two teeth
and *leaves it stopped*, so letting go starts it where it stood rather
than wherever the world's clock got to meanwhile — the reason the one
clock is now a number this loop adds to instead of a reading of
`performance.now()`. That is path-dependent and it is meant: what "not
a physics engine" refuses is an integrated *picture*, and here the
position of every part is still a pure function of the one number.

A gear coasts the same way on its own, and **coming back is mesh math,
not an ease**. It stood still while the machine turned, so its phase is
out by any old fraction of a tooth — and a fraction of a tooth does not
re-engage, it grinds. Teeth are periodic, so a lag of a *whole* tooth
is no lag at all: the bite lands on the nearest one, paying the
difference by turning a few percent slow or fast on the way in, where
the gear is off its bearing anyway and has the room. Two teeth of
window is what makes that price a few percent rather than a visible
reversal, and `gears.test.js` draws the landing to prove it meshes.

Also retired with the bar: the profile picture. `UserImg.svelte:20`'s
2px `#ef6c00` admin outline was the only ambient admin cue; it is
duplicated as a text tag in the identity card (`Identity.svelte:133`),
so an *ambient* signal is lost but no *checkable* one — and an ad-hoc
hex `plan.md:254` wanted folded into the hue vocabulary goes with it.

## The overlay — decided, including the old crux

**The ring is an anchor.** This reverses `plan.md:129-139` (struck
through there), whose reason — the overlay could not get you home —
was sound and is now dissolved rather than argued with: the ring is
already labelled (`rim-name`, `Gears.svelte:390-392`) and
state-truthful, satisfying `plan.md:312-313`. The metaphor flattens a
little ("talebox is one of the things you can tap"); paid knowingly.

- **Opening:** tap the corner. The frame is conserved: the serration
  fades as the ring blooms (wide) or slides to become a rack (narrow);
  your gear rolls out of the corner and **leads** — it enters first,
  already spinning, phase-continuous because it is the same node.
- **Your gear is the driver:** the solver holds at any β
  (`gears.js:172-182` — "That holds at *any* β — which is the whole
  trick"), so the overlay's β is solved *from your gear's current
  phase*. Everything else lands relative to you; the arriving gear
  owes no debt, ever.
- **Background:** faint blur + the app's own hue tint (the tilt of the
  island you opened it from), not talebox's — so the launcher belongs to
  where you're standing. `--h`/`oklch` are in scope; `backdrop-filter` is
  the cheap route; verify under Tauri's asset protocol (`app stack
  --bundled`, per `interiors.md:245-247`). The one surface in the overlay
  that stays talebox-coloured is its right rack (`--rim-h` pinned to
  `--hue` in `Machine.svelte`).
- **Overlay → home is not a navigation.** Tap the ring and the machine
  is already on screen: the blur resolves into the home background,
  the strips fade in. The machine *settles*.
- **Back button:** opening pushes a history state; back closes the
  overlay. Miserable retrofitted, so it ships with the overlay.
- The overlay inherits the bar's on-demand jobs: identity (the card —
  landed beside the field, so the way out is two taps from any island,
  `Shell.svelte`; SHELL-2), badges if they ever un-refuse
  (`plan.md:231-236`), and search — the field at the top-right opens it
  (below).

## Search — built (2026-09-07)

Deferred by the first revision because it had no place: a field in the
bar was rent on every screen for a thing you reach for a few times a
day, and the corner was spoken for. It has one now, and the discipline
above decides all of it:

- **A takeover, not furniture.** `web/common/comps/Search.svelte` is the
  same surface chunk's private Ctrl-F was — full-screen, the field
  autofocused — so it goes *over* the machine and berths it (the house
  default, the bottom border) for exactly as long as it is up. Closed,
  it costs nothing: no pill, no glyph, no ambient pixels.
- **Two ways in, no third.** Ctrl-F / ⌘F anywhere in the shell
  (`Shell.svelte` binds it; the browser's find-in-page would comb the
  island's DOM, the wrong haystack for "where did I put it"), and the
  field the launcher shows top-right — the launcher is where the bar's
  on-demand jobs went, so a phone reaches search in two taps and the
  corner stays the gear's. Opening the search closes the launcher: two
  takeovers over one island is one too many.
- **Scoped, then widened.** `Here` is the island you stand on, when it
  has a source; `Everything` is every island this box carries. It opens
  on `Here` where it can and on `Everything` where it can't (home, the
  panel). The rules are `@utils/search`, under test.
- **Rows are links.** Every hit is `<a href="/x/{id}">` — the universal
  link — and Enter *clicks* the active row, so the keyboard, a
  middle-click and the shell's delegator all see one link.
- **The voice**: `Search…`, `Here` / `Everything`, `No hits.`, `…and N
  more`. Nothing else says anything.

**Back closes it** (SHELL-6, 2026-09-21): opening pushes one history
entry and `popstate` reads it — the launcher's contract, copied.
Escape, ×, or a row close in place and clear the flag from the current
entry, so a later Back is a real Back.

Not yet: the node resolves a local `/x/` to chunk's `/page/` only, so a
media row's link needs the resolver to learn kinds before it lands.

## The entrance — rolling in, from the mesh math

The solver's central property is an animation contract, not just a
layout one. `solve_ring`'s planet phase (`gears.js:104-114`):

    p = ½ + (N_planet − N_ring)·γ/2π   (mod 1)

is a closed-form function of position along the mesh — a planet
travelling from γ+δ to γ has a *known* rotation at every point of the
trip. That is "fade in a few degrees counter-rotation-wise and speed
up into the resting position", and it has a name: **rolling without
slipping**. The angular velocity during the roll is
~~N_ring/N_planet~~ **(N_ring − N_planet)/N_planet** of the carrier's
(Willis, with the ring held — the doc was one out) — still 1.7–2.7× at
real tooth counts, so "speeds up, then settles" *is* the gear ratio.faster than the resting spin — so "speeds up, then
settles" *is the gear ratio*. Nothing tuned by eye.

- **δ is the one free parameter** — settled at 1.6 rad of the planet's
  own turn (`entrance/schedule.js`'s `SWEEP`), a constant rather than a
  knob: the tuning surface is tempo only.
- **Free flight is free.** Before contact nothing is meshing; carry
  current spin. The gear arrives phase-correct because it rolled the
  last stretch — no discontinuity to hide.
- **Provable.** `gears.test.js` already turns paths into polygons and
  asserts no two outlines overlap through a whole cycle; an entrance
  is more frames with a second parameter.

### Choreography — decided where marked

- **Your gear first** (decided — it rolls out of the corner), then the
  rest at a couple hundred ms apart in **last-used order**. Recency
  needs a store; nothing tracks it today (one `localStorage` key).
- **Recency drives entrance order; positions stay stable** (standing
  suggestion, **open** until felt): a launcher whose items move is a
  launcher you can't learn, and the first-item shortcut is already
  yours — you're in that app.
- **~~The final narrow shape~~ — settled, and it is the bezier.**
  `solve_curve` is built. The orientation *is* the design:

  - the rack stands **vertical on the right edge**, bottom-right to
    top-right — the thumb's edge
  - the **head is your own gear**, seated on that rack at the
    **bottom-right**, in the corner the hand is already in; it is the
    one the entrance leads from
  - the curve sweeps from that seat up and across to the **top-left**,
    and the rest of the machine lands along it, arriving from the top

  So `apps[0]` is not "the first island", it is *the island you are
  in*. This is the one place the launcher reorders, and it is not a
  breach of "positions stay stable": the head is not a position, it is
  a **seat** — the single gear that meshes the driver. Ring and train
  keep registry order.

  This looked like the expensive option and wasn't, once the right
  question was asked. The objection was that a hand-drawn shape can't
  be meshed, and that is true **of the train and only of the train**.
  A chain's phases all follow from its head's plus the bearing of
  every link (`wind`, `gears.js:466-478`), and fixing the curve is
  exactly fixing those bearings — so the whole machine hangs on one
  free number, the head's own phase. Spend it on **one** driver and
  the shape goes back to being an *input*. `solve_train` closes on two
  racks because two racks is what unrolling a ring means; that second
  equation is what forces it to buy the layout instead of being given
  one (rack spacing searched, folds an output, `gears.js:701-706`).
  The overlay never needed the second rack — the frame it conserves is
  the serration, which is one rack. So the third layout costs *less*
  code than the second, not more.

  What actually has no slack is **length**: a chain is `Σ(rᵢ + rᵢ₊₁)`
  long, dictated by tooth counts, and the curve is as long as the box.
  The scale gives — `fill` says how much of the curve the chain may
  eat, and the frame is bisected until that holds. Adding an island
  draws smaller gears instead of breaking the layout, which is the
  bargain the ring already makes when `ring_teeth` widens.

  Two things that had to be got wrong first, both recorded in the
  tests: **a link is a chord and `fill` is a share of the parameter**
  (matching the *arc* length looks equivalent and isn't — a bendy
  enough curve measures long while the chord between its ends is
  shorter than one link, and the chain runs off the end of a curve
  that measured fine, so the frame search bisects on the seating
  itself); and **the shape's fractions place centres, so they must be
  inset by a tip radius** or the first and last gear hang off the
  screen.

  The curvature floor everyone worries about turned out not to bind:
  `clears` allows a deviation of 102–114° per joint at these tooth
  counts, which is a radius of curvature of about *one gear*. It is
  still checked, because an S-bend brings far pairs into play; it just
  never fires on a sweep.
- **Racks never enter.** An entering rack is a large moving path with
  no natural start (`gears.js:62-66`). The serration is *already
  there*; the overlay's racks fade or slide, never fly.
- **Drive order** is the one thing the solver lacks: which elements
  drive (racks, ring) and the dependency depth of the rest. A small
  additive output, and what stagger timings are derived from rather
  than authored.

### One clock, and the bug not to re-create

1. Entrance progress is a value advanced by the *same* rAF tick as
   `--phi` (`Gears.svelte:220-228`) — never a parallel CSS animation
   (`interiors.md:239-242`). This is the same plumbing as
   `interiors.md:254-258`'s `zoom_to(name, progress)`: **the entrance,
   the dive, and the visit are one piece of infrastructure.** And it is
   stricter than "same tick": the roll is *slaved to the same reading*
   (`ent.t = s − s₀`, no private capped delta), and priced against the
   machine's phase at its own t = 0 (`start(…, phi0)`) — the machine
   has been turning since mount, and a purchase priced at phase zero
   grinds precisely the co-rotating pairs, two apart in the chain.
2. Gears flying in on every load was a **bug** (`Gears.svelte:161-178`
   — the first measured solve read as a fly-in). "The first placement
   is a cut, every one after it is a glide" survives; an intentional
   entrance is triggered by *the overlay opening*, never by the first
   solve. `settled` stays.
3. `prefers-reduced-motion`: the machine is already frozen at a
   solved, meshed frame; the entrance's answer is a crossfade
   (`interiors.md:243-244`), the visit's is a sliver↔half-gear
   crossfade, the jam's is already static.

### Ring ↔ train, mid-entrance

Both layouts speak the same units and place every gear by a transform
of a path centred on its own origin (`Gears.svelte:19-25`), so a
mid-entrance layout switch is: carry over whatever has arrived (the
keyed each + `.glide .place` already tween it), let the not-yet-arrived
finish their roll-in against the new layout. One boolean and one
progress value per gear. Ring → train drops the ring (fade), racks
slide; train → ring fades the ring in, gears glide to bearings. The
shared remaining cost is the viewBox tween, also owed to the dive
(`interiors.md:231-238`).

### The dive

Selecting an app in the overlay: its gear grows to cover the screen —
the cheap main-view swap — then recedes into the top-left corner and
parks as the sliver of the new island. Leaving to home is the reverse
shape: the machine unfolds and settles. One object, pure transforms,
phase-continuous throughout.

## Not a physics engine — decided, again

What exists is a *closed-form kinematic solver* — positions, phases,
speeds, rack travel, all analytic from one integer per gear, proved by
polygon intersection. A physics engine would lose on all three axes
that matter: determinism (integrated state is path-dependent — two
visits, two pictures, and nothing for `gears.test.js` to assert), the
one clock (an integrator's output depends on its history, which makes
it a second clock even inside the same rAF tick), and correctness
(teeth would interpenetrate at some ratio on someone's phone). The
animation problem is *scheduling*, not dynamics, and the scheduling
inputs (drive order) are a small additive solver output.

## The mark, the wordmark, and the etch

**The chrome is the planned mark, realized.** `plan.md:125-128` wants
"chunk's gear meshing with a fragment of the talebox ring, in chunk's
hue" — the serration + visiting gear *is* that image, live, in every
app. The hardcoded Material path in `Shell.svelte:33-39` retires with
the bar.

Treatments (free ground — the docs are silent on typography):

- **The frame's word: etched.** Inverted bevel via geometry, **never
  an SVG `filter`** — the rim text lives inside a per-frame-transformed,
  `will-change` promoted layer (`Gears.svelte:528-533`), and a filter
  there re-evaluates every frame. Two copies of the same `textPath`,
  one offset a fraction of a unit and lighter. Both from the tone
  vocabulary so the dark-mode retune (`Gears.svelte:561-566`)
  survives.
- **The app gears' labels: graffiti.** Higher chroma, less engrained —
  and in the chrome, on the stationary axle cap. Gotcha that blocks
  it: the label `<text>` (`Gears.svelte:437`) is a *sibling* of
  `.gear`, and `--h` is declared on `.gear` (`:431`) — the hue is out
  of scope. `--h` moves up to `.place` or the `<a>`
  (`Gears.svelte:546-553` explains why it must be redeclared on the
  consuming element). "Higher chroma" walks toward loud, and loud is
  reserved for state (`plan.md:36-38`) — **knob**.

Labels stay readable and thumb-tappable (`plan.md:127-128`).

### What the metal turned out to want — built

Tuned by eye on `/hue`, which paints both themes at once. Five
decisions, and one thing shelved:

- **The rim left `--background` for a mid tone (`--rim-l`).** An
  engraving needs headroom either side of its ground; 0.955 has 0.045
  of it upward, where oklch can barely hold chroma anyway, and 0.23 has
  the same problem pointing the other way. In the middle the cut can go
  both ways in both themes.
- **Light and dark are decided in one place.** `water.css` ships
  *scalars* — `--rim-l`, `--etch-*`, `--grain-*`, `--sel-*`, `--hov-*` —
  and the element that knows the hue composes the `oklch()`. They have
  to be scalars: the rim takes safety's hue and a gear takes its
  island's, so a colour built up there would bake `--h` in and no
  descendant could rejoin it. It is also the only reason a page can
  show both themes side by side; a component reading
  `prefers-color-scheme` can only ever show you the one you are in. The
  per-component dark blocks are gone.
- **`--sel-l`/`--sel-cm` are no longer `--selection`'s twins.** They
  paint a gear's line, not a text highlight. Don't retune them
  together.
- **The finish is scattered notches, seeded.** Concentric turning marks
  were the first try and were wrong — rotationally symmetric, so they
  held dead still while the ring turned and read as a drawn diagram.
  Scattered marks turn with the metal. They keep off the rim's words (a
  fixed wedge; the words turn with the rim too), and on the train they
  ride the *word's* conveyor rather than the rack: same speed either
  way, but each pattern is only seamless across the loop it repeats on,
  and the gap left for a word has to come back around on the word's
  beat. Density carries over from the ring, so unrolling doesn't change
  how finely the metal is worked.
- **The etch is written and defaulted off.** Three copies within a
  whisker of the metal's own tone is the only version that reads as
  *cut* rather than as ink on it — give the body its own colour and the
  walls turn into a drop shadow — but at this cap height cut and
  legible never quite met. The knob (`cut`) is geometry and stays a
  prop: a `<text>` on a `<textPath>` has its own x/y ignored, so the
  relief is three arcs. That is how it spent a while looking like a
  knob that did nothing.

And two things the ring hid and the train didn't. A stopped gear kept
following the clock — `held = phiu` in a reactive statement makes phiu
a dependency, so the frozen frame was recomputed every frame it was
meant to be ignoring; it is a per-name map read through a call now,
and that map has since become the clutch (above), which coasts rather
than freezes but keeps the same rule about what may not be a
dependency. And
a jam anywhere used to stop everything to its right: the right rack is
a **driver** — both racks are the one rim, unrolled — so the walk runs
from every end a run is driven from, and a gear only stops when the jam
cuts it off from all of them.

## Link hygiene on the gears

Symptom: Chromium paints a visited gear black; underlines appear.
`Gears.svelte:422-426` emits `<a class="app">` and the stylesheet
never touches `color`, `text-decoration`, `:link` or `:visited`;
water.css's unqualified `a` rules apply inside SVG too. The likely
mechanism (**unverified in a browser**): Chromium's visited-link pass
ignores custom properties, `fill`/`stroke` are on its allowed list,
and every paint in the machine goes through `var()` — dropped var,
SVG-initial fill, black. If so a `var()`-based fix cannot work; use
water.css's own literal-then-var pattern:

```css
.app, .app:visited { color: inherit; text-decoration: none; }
/* literal first, so the visited pass has something that survives */
.app .gear path { fill: #fff; fill: var(--background); }
```

Cheap to confirm: set one literal and click a gear.

## Relocations

### Download my data → the account page — decided

From the home strip (`Home.svelte:135-143`) to
`web/apps/auth/Account.svelte` — "Your account", not admin-gated,
already where the identity card's Settings points. Carry the caveat
that `download` is honoured in the path shape and ignored cross-origin
(`Home.svelte:130-133`); `app_href` already handles chunk-endpoint-on-
auth-page. This argues with `plan.md:242-243` ("the exit hatch is a
right, one tap from home"): the *right* is discoverability, "one tap"
was its expression — restated here deliberately, because that sentence
is what put it on home.

### Safety: ambient everywhere, detail in auth — decided

The session's synthesis, stronger than either "keep the strip" or
"move it":

- **Ambient:** the serration's hue *is* the safety channel, on every
  screen of every app, and the ring's hue is the same statement on
  home. This answers the old argument that bites ("an absent safety
  strip reads as a safe one, which is the one lie this page cannot
  tell", `Home.svelte:18-22`) better than the strip did — the frame is
  always present, so safety is never absent, and the day it turns
  amber it turns amber *everywhere*.
- **Detail:** lives where the docs already put it — safety links to
  the fed map in auth rather than embedding it
  (`federation.md:183-184`; duplication refused by `plan.md:33-35`).
- The home strip's fate (fold into one household line, shrink, or keep
  while trust builds): **open**, now low-stakes, because the ambient
  job no longer depends on it. Not into the admin panel, ever — it is
  a member's question (`plan.md:24-25`).

## Resources per node — and the field that already exists

Auth is where the *page* belongs; vreji is where the *number* comes
from. The whole path is built and one line short: `Beacon` carries
`free_bytes` (`common/src/wire.rs:176-179`), vreji logs it
(`vreji/src/fed.rs:200-208`), reads it back (`:628`), the CLI prints
it (`:533-542`), `GET /vreji/safety` ships it in `replicas[]` — and
**nothing ever fills it** (`Beacon::now` leaves it `Default`;
`Node::beacon`, `talebox/src/fed/node.rs:241-248`, sets only `heads`).
Real measurement exists once, local-only
(`vreji/src/safety.rs:127-223`).

Smallest honest path: lift the free-space read into `common`, fill
`beacon.free_bytes`, and every consumer above becomes true. Render
where a peer row already exists — `Safety.svelte:167-186` iterates
`safety.replicas` and ignores the `peer.free_bytes` already in its
payload; guard on `> 0` (old builds beacon zeros).

Constraints that stand: no dashboard (`federation.md:199-204` — a
number is a sentence or a row, not a grid); the wire is broadcast-only
by design, so per-node numbers are self-reported and gossiped, and
live polling is a protocol change; auth's `DocView` is a pure
projection of the signed doc, so join client-side rather than teaching
auth to read vreji's database; and label the number as pool-only —
`pool_bytes` walks `POOL_FOLDER`, kurji never seals, and on a photo
box the pool is a small fraction of the truth.

The onward link is nearly free (`GET /vreji/pool_scrub` is a per-pass
series with blob count and byte total). And per-island bytes unlock
the knob the machine already designed in: `sizes` from how much each
island actually holds (`Gears.svelte:74-78`) instead of the hardcoded
`Home.svelte:89-104`.

## The playground — built, at `/play`

The one animation that wracked brains — how the chrome shows work and
trouble without crowding the eyes — is settled in a sandbox, not in
argument. A throwaway page (dev-only entry) mounting the shell machine
in two scenes, everything a pure function of one progress value so
whatever survives transplants without rework:

**Scene 1 — the chrome.** Serration + gear with knobs: tooth pitch
(6–28px sweep — widened after the first pass settled at the old
ceiling), rest sliver depth, visit depth (with the
visible-contact threshold marked on the slider), linger duration, tick
duration and its ratio-derived ease, coalescing cap, disengage gap
(2–4px), catch-up whirr speed, remote-tick toggle, safety hue states
(good/degraded/bad from the tone vocabulary), etch and graffiti
treatments on/off, `prefers-reduced-motion` toggle, and a **Save**
button plus a **Fail** toggle.

**Scene 2 — the machine.** Per-gear disengage vs. whole-machine stop;
the train's honest half-stop; ring-hue-as-safety readability; the
disengage's static readability in the frozen (reduced-motion) frame.

It mounts the real `Gears.svelte` and `Chrome.svelte` and speaks through
the real `work$` channel — though since the shell moved to
`Machine.svelte`, `Chrome.svelte` is the playground's own parked pose, so
what scene 2 teaches about the parked gear is a claim about `/play`, not
the shell.
A **Copy KNOBS** button writes the settled values out; they have now
landed in `@utils/chrome` and the page can go once the second finding
below is answered.

### What it falsified — one settled, one open

Two sentences above did not survive contact with the geometry. The
first has now been decided at the slider and the text above is
rewritten to match; the second is still the reader's:

- **~~"An ~8px tooth-sliver … visually merging with the serration's
  end."~~ — settled.** It doesn't merge, and it can't. A gear meshing a
  rack rides one pitch radius *below* its pitch line — that is what
  meshing is — so what shows at rest is the gear's right edge, half a
  diameter down the left border, not a nub tucked against the
  serration's end. Turned by eye, the answer was **more gear, not
  less**: at 40px the crescent is plainly one object with the serration
  — the machine, cropped — where the ~8px this doc proposed reads as
  two unrelated marks. Five times the proposed rent, and still a
  hairline's worth of the screen next to the 51px bar it replaces.
- **The train often cannot disengage at all.** "Disengage: the jammed
  gear drops out of mesh" is free on the ring — every planet falls into
  the hole, the same short drop, always. In the train a gear is hemmed
  in by a rack on each side: sideways is a rack, lengthways is a
  neighbour, and there is no *short* way out. `retract` reports `d = 0`
  for those (a lone gear spanning both racks always; two of four on a
  phone-shaped box) rather than inventing a direction, and the machine
  has to say it another way. This sharpens "it does make narrow louder
  than wide" into something stronger: **narrow may have to answer with
  the stop**, and the disengage may be a wide-layout vocabulary that
  the train borrows only where it has room.

  **Escaped for the overlay, by the curve — and the reason is not what
  it looks like.** `solve_curve` hangs the gears off *one* rack, and
  every gear past the head retracts, at every box shape tested. But it
  is **not** "a curve has room": a curve drawn *along* its rack
  reproduces the train's problem exactly, and the gears it pins are the
  ones in the **middle** — hemmed between the rack and two neighbours,
  which is the same place and the same reason the train loses them.

  What buys the daylight is the curve **leaving** the rack. The
  disengage is available not because the layout is curved but because
  the shape is one you get to draw, and the shipped one goes somewhere.
  `gears.test.js` holds both readings — hugging pins, leaving doesn't —
  so the knob can't be turned back by accident.

  It survives for home, whose narrow pose is still the two-rack train,
  and that is the right place for it to survive: home is the ring, and
  the train is the ring unrolled. The head keeps one foot on the rack
  whatever the shape, so it alone can still pin at some sizes.

The bound is worth naming, because removing it looks like a fix and
isn't: a direction search with no cap will happily pass *through* a
neighbour and report the daylight on its far side. That is a real gap,
three radii away, and it reads as the gear having left the building.
Nothing further than the gear's own tip radius counts as a disengage.

## What this refuses

- **A second clock.** Every value — tick, visit, entrance, dive — is
  advanced by the one rAF tick.
- **A physics engine.** The solver is exact and proved; dynamics would
  be approximate and untestable.
- **A second machine.** One instance, four poses, in the shell. Two
  machines is two answers to "where am I".
- **Permanent furniture for known facts.** No bar, no status LED, no
  persistent gear. The serrated hairline is the entire standing rent;
  everything else appears only when there is news.
- **Conflating the two greens.** Motion is sync, hue is safety,
  different elements. A green that means two things means nothing.
- **Text on moving teeth.** Teeth are periodic, text is not — the
  cheat family, always.
- **A hand-authored curve for any layout.** If gears sit on a curve,
  the solver owns the curve.
- **Motion on the first solve.** The first placement is a cut
  (`Gears.svelte:161-178`); entrances are triggered by intent.
- **Safety behind the admin gate.** A member's question, and now an
  ambient one.
- **A per-node dashboard.** `federation.md:199-204`.

## Implementation notes — the route

| Move | Frontend-only? | Backend work | Blocked on |
|---|---|---|---|
| ~~Gear link hygiene (`:visited`, underline)~~ | ✓ | — | **written**; confirm in a browser |
| ~~`--h` up to the `<a>`; etch + graffiti treatments~~ | ✓ | — | **built**; chroma loudness is a knob on `/play` |
| ~~Download my data → `Account.svelte`~~ | ✓ | — | **built** — "Your data", between your sessions and your system |
| ~~Machine → shell singleton (out of the home island)~~ | ✓ | — | **built** — `Shell.svelte` is the machine; the bar is gone |
| ~~Serration component (rack pose, safety hue)~~ | ✓ | — | **built** — `Machine.svelte` (the shell's; `Chrome.svelte` is `/play`'s) |
| ~~Safe-area variables + corner decree~~ | ✓ | — | **built**; `expose` lifts them to `:root` |
| ~~Tick contract store (`web/common`, islands report)~~ | ✓ | — | **built** — `work$` in `@stores/chrome` |
| ~~Transient gear (rest/visit/jam, coalescing, whirr)~~ | ✓ | — | **built**, and the knobs are **turned** — `KNOBS` is a decision now |
| ~~Playground page (two scenes)~~ | ✓ | — | **built** — `/play`; retire it after the train's jam is answered |
| ~~Islands actually reporting (`fired`/`landed`/`failed`)~~ | ✓ | — | **built** — two transport seams, not four islands |
| ~~Overlay (blur+tint, ring anchor, back-state)~~ | ✓ | — | **built** — the pose swap is still a crossfade, not the roll-out; verify blur under `--bundled` |
| ~~Search overlay (scoped, widen, universal links)~~ | ✓ | — | **built** — `Search.svelte` + `@utils/search`; media rows wait on the node's `/x/` resolver, Back-to-close is a knob |
| Entrance roll-in + drive-order solver output | ✓ | — | δ knob |
| Recency store (entrance order) | ✓ | — | order vs. stable position (open) |
| ~~Narrow overlay shape~~ | ✓ | — | **built** — `solve_curve`: one rack, a drawn curve, `fill` the knob |
| viewBox tween (shared with the dive) | ✓ | — | — |
| Home strips: safety line's final form | ✓ | — | open, low-stakes |
| Fill `beacon.free_bytes` | ✗ | free-space read into `common`; one line in `Node::beacon` | — |
| Free space on the peer row | ✓ | — (payload has it) | — |
| Per-island bytes → gear `sizes` | ✗ | per-dataset attribution the pool records lack | is "pool only" honest enough |

Sequencing. The first block still pays row by row — link hygiene and
the label hue are an afternoon, and `beacon.free_bytes` is the
cheapest true thing on the list, independent of everything. The new
gate is **the playground**: the tick/visit/jam is the one piece taste
must sign off before the chrome ships, and it exercises the same
per-gear progress plumbing the entrance and the dive need — build the
plumbing once, under the playground, and the overlay and dive inherit
it. The machine-to-shell move can land before or with the playground;
nothing else starts until the singleton exists.

That gate is now **passed**. The knobs were turned by a person and the
values in `@utils/chrome` are theirs, not this doc's guesses — pitch
15, sliver 40, visit depth 30, roll 0.2s, and the rest where they
stood. The pattern in what moved is worth keeping: every value that
changed got *bigger* (the two that mattered most pinned the sliders'
ceilings, since widened), and the one that shrank was time. The chrome
wants to be read at a glance, and a glance needs size and speed.

What remains before the chrome ships is the second finding — whether
narrow answers a jam with the stop — and then the singleton, which
everything else waits on.

Where it lives:

| | |
|---|---|
| `web/common/utils/gears.js` | `rack_h`, `seat_h`, `retract` — the serration, the seat, the disengage; `solve_curve` — the overlay's narrow pose |
| `web/common/utils/gears/clutch.js` | the disengage in *time*: the coast off the one clock, and the bite back onto a tooth of it |
| `web/common/utils/chrome.js` | the knobs, the poses, the visit/jam/whirr schedule |
| `web/common/stores/chrome.js` | `work$` and the four events |
| `web/common/comps/Machine.svelte` | the shell's machine: every pose in one DOM node — parked (the serration, the notch variables, one rAF clock), opening/open/closing, the dive, berthed |
| `web/common/comps/Chrome.svelte` | the parked pose alone — the `/play` playground's, not the shell's |
| `web/common/comps/Takeover.svelte` | "this surface owns the screen" — mounted inside the block that draws one |
| `web/common/comps/Search.svelte` | the search: a takeover over the island, the launcher's field, Ctrl-F's answer |
| `web/common/utils/search.js` | scope, grouping, the cursor, which ask counts — the overlay's rules, under `search.test.js` |
| `web/common/optics/styles/index.css` | `.serration-pad` / `.notch-clear` / `.notch-drop`, the notch discipline's whole vocabulary |
| `web/common/comps/Gears.svelte` | `jams` / `stop` / `safety` / `etch` / `graffiti` / `layout` / `curve` / `frame_href` |
| `web/apps/talebox/Shell.svelte` | the shell: which pose it wishes for, and the island it belongs to — `Machine.svelte` owns the transitions |
| `web/apps/talebox/shell.scss` | the layer — `#chrome` over `#island`, and `--machine-h` |
| `web/common/stores/islands.js` | `island$`, and the `data-island` the layer keys off |
| `web/apps/play/` | the two scenes |

Proved rather than eyeballed, in the file that already does that:
`gears.test.js` rolls a gear the length of the serration and through
its ticks and asserts the outlines never touch, and drops every gear of
every layout out of mesh and asserts it lands in daylight.
`chrome.test.js` runs the schedule a frame at a time and asserts the
things the tick contract actually claims — whole teeth, one visit per
burst, the cap, the uncapped backlog behind a jam, and the same picture
from the same events.
