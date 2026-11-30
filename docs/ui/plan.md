# The UI plan — one machine, many islands

> **Status: built** (2026-09-07) — the shell, the lazy islands, the hue, the
> gears, the home strips, every app an island, the chrome's search overlay
> and `Resolve`'s local phase are in. `docs/ui/atlas.md` has the routes as
> built; the interiors, the federation map and the surface's still-owed
> findings are sections below.

The web surface: the front door, the shell that makes nine apps one system,
and the revamp each app needs to stand in it as its own island.
`docs/ui/chrome.md` owns the chrome; the app docs own each room.

## The rules

1. **Every element answers a question the person at that tier actually has.**
   Guest: *what is this, can I trust it, how do I run it?* Member: *open my
   stuff, find a thing, is our data safe, is anything waiting on me?* Admin:
   member + *is anyone waiting on ME?* An element that answers nobody's
   question is removed, not restyled.
2. **Silence over ceremony.** `Safety.svelte` is the house pattern: a
   capability-gated fetch that renders **nothing at all** when refused.
3. **One mechanism per job, and the deep screen lives with its data.**
   Conflicts in chunk, ceremonies in auth, logs in vreji; the system layer
   badges, links and embeds, never re-implements. A view two apps carry
   copies of is in the wrong place.
4. **Green is quiet, red is the only loud color** — one line when healthy,
   detail a tap away, never a default.
5. **Show, don't tell.** The screen says things with form — picture, shape,
   size, position, colour, motion — and words are only for what a person
   must actually read (§The vocabulary, §Show, don't tell).

## The shape — shell + islands

**One long-lived shell page owns the system; each app mounts inside it as a
lazy, isolated island.** The shell owns the chrome (gear mark, search,
identity + honesty, badges), the router, shared stores and socket lifecycles;
lazy islands are plain `import()`.

- **An island** is its app's own Svelte root, not a component in the shell's
  tree — Svelte 4 has no error boundaries, so roots are the isolation: a
  throwing island cannot unmount the shell. The **destroy contract** makes it
  mountable *and unmountable* (release sockets, listeners, stores); sockets
  are registry-owned, refcounted singletons.
- **The view registry** is the one file the shell reads: per app a manifest —
  name, gear, hue offset, route prefix — plus lazy imports of the root and its
  inline views; it powers cross-app navigation and `Resolve` alike.
  `registry.js` stays loader-free so the guest door can share it; the
  shell-only `islands.js` holds the `() => import(...)`s, each through the
  app's one-line `island.js` seam.
- **Guest doors stay static MPA** (`home.html`, `run.html`, `what.html`,
  public `/page/{id}`): the split is *guest door vs. the system*. The shell is
  the only member door — `app = true` in `config/routes.toml` is the contract,
  old member urls 302 to `/app/…`; samn and zarci are `optional`.
- **System concerns land once** — the drawer/user-card pattern
  (`web/common/comps/Drawer.svelte`) lands once in the chrome, not per app.

### The shell's other pose: a screen

The shell mounts two top-level poses, and the pose decides what is mounted at
all. `Shell.svelte`'s `{#if screen}` draws the **television** — `Vidni` when
there is a session, `Pair` when there is none — and mounts **no machine**: no
chrome, no gears, no island. Every other path is the machine (chrome + one
island). The pose is the device's own word, and each half keeps it where it can
— the app's `device.json` beside `device.key`, a browser's `localStorage`
(`web/common/stores/pose.js:9`, `:18`, `docs/vidni.md` §1) — and an island never
knows which pose it is drawn in — in the screen pose no island is mounted at
all. What a screen needs — the pairing code, the remote's keys, the stage's two
channels — is `docs/vidni.md`'s record, not this plan's; this plan stops at the
shell that has both poses.

### Routing

One `config/routes.toml` edit, both consumers (nginx and `web.rs`'s door)
pick it up: `/app/…` serves the **shell's** html catch-all and the shell
router mounts the island. `home.html` stays `= /`, the guest door; a
logged-in arrival quietly bounces to `/app`. `/x/{id}` is the one link for any
resource — each slepau's public face is asked in turn, an unknown id is an
honest 404 (`slepau/talebox/src/web/resolve.rs`) — and a cross-island link is
an `<a href>` through `app_href`, linted by `web/lint_islands.js`.

## The gears

Meshed gears are apps working as one machine, so the gears are **the app
switcher, everywhere**:

- **Live, from truth.** One gear per slepau this box carries, probed and
  driven by socket status — never a hardcoded `inactive`. Spinning = up;
  stopped = unreachable; absent = not in this build. Inside an island the
  masthead mark is that island's gear meshing with a ring fragment, in its
  hue: "you are here."
- **The mark is a link to `/app`.** The overlay switcher could not get you
  *home*, so it was deleted; the home island is the launcher. It returns only
  when the *ring* is an anchor — that question is `docs/ui/chrome.md`'s.
- **One component**, hero-sized on the guest door and alive on the home
  island; layout for n gears is computed (`@utils/gears`, `gears.test.js`).
  **Entering an island is a dive into its gear.** The maths is closed-form
  and its tolerances are *stated*: two meshing teeth are drawn `CLEAR`
  narrower per flank than the trapezoid `TOOTH` describes, so the tightest mesh
  the machine can draw keeps a measured 0.13 module units of air — the test
  sweeps a whole cycle of every pair of tooth counts the registry can hand it
  and floors the number, rather than asserting "no overlap" about outlines
  that are meant to interlock. The ring's tooth count is the smallest integer
  that holds its planets (bisected, not guessed), and its planets close the
  turn to 1e-15 rad.

## Color — one hue, small offsets

One family-configurable **MAIN hue**; each island sets only `--hue-offset`,
and every colour derives in OKLCH, so islands differ in temperature, never
legibility. The palette was chosen by eye in the `/hue` playground and is
locked: `hue: 150`, ground chroma `0.024`, accent `0.2`, offsets auth +15,
chunk −15, kurji +30, vreji −30, rilti +75, samn +45, zarci −45 (talebox, login and
emojis sit on the main hue). The tokens live in
`web/common/optics/styles/water.css`; `web/apps/play/hue.js` holds the locked
defaults and `hue.test.js` holds the two files token for token.
`--tone-ok/warn/bad` never rotate — green must always mean safe. kurji is a
**darkroom** (`dark: true` puts `.darkroom` on `<body>`).

## Search — one overlay, scoped by island

`web/common/comps/Search.svelte`, mounted once by the shell: **Ctrl-K** anywhere
in it (⌘K on a Mac), or the magnifier on the identity card in the launcher's
corner (`Identity.svelte` → `@stores/chrome::search$`) — closed, it costs no
pixels. **Ctrl-F is never taken**: the browser's own find is the right tool for
"where is the word in front of me", and the shell binds no key for it
(`Shell.svelte`'s `on_key` answers `k` and nothing else). It opens
scoped to the island you stand on when that island has a source, and one tap
flips to everything. Sources are declared in the manifest and loaded lazily
through the `island.js` seam, so the guest door's bundle is untouched; a row's
`href` is where it lands, worked out before it is drawn — `/app/tavla?c=…`,
`/app/chunk/well/…`, `/app/kurji/k/…`, paths the shell's delegator owns, so a
click swaps the island in place and can never load a document — and the
universal `/x/{id}` is only the row nothing can land in the shell (a message,
an id no island claims), which says so on the row itself. Results group by
app, a row showing the
one-line excerpt the source's own server framed around the match when it made
one, the matched word marked by weight (`@utils/match::split`) and the hit's
stamp beside it where the source dates it. One matching rule serves every
source — `@utils/match` (`words`,
`holds`), the JS half of `common/src/search.rs`: the query is cut into words,
every word must land as the start of a word of the field, case folded — so a
query means the same thing to notes, media and chats. The rules — scope,
grouping, the cursor, which ask counts, where a row lands — are `@utils/search`
under
`search.test.js`; the matching rule is under `match.test.js`. Back closes it
the launcher's way (push on open, `popstate`
reads it — SHELL-6, fixed 2026-09-21).

## Resolve — content intertwines, not just navigation

`web/common/comps/Resolve.svelte`: give it any `/x/{id}` and it asks the
registry who renders that kind, lazy-loads that island's inline view through
the `island.js` seam, and renders it in place — media inside a note, a note
inside another note, a chat or a **message** inside either. **The id's shape
narrows the kind; it no longer names one** (`@utils/resolve`, tested without a
DOM): tavla's conversations are a chunk note's own two quints
(`conversation::u32_to_proquint`) and its message nodes a media's four, so
`kinds_of` returns the candidates in order — the `app` a search row came
from first when there is one, then the shape's — and the component asks them
in turn, keeping the first that says ready. Both sides of each collision are
listed now (`@stores/registry`: kurji for media, tavla for messages and
chats), so a four-quint id is a card when kurji refuses it. That is the
client's half of
the door's ask-in-turn (`slepau/talebox/src/web/resolve.rs`), which survives
the collision because it asks *every* kind and takes a hit over a refusal —
kurji first, then tavla's room and its message face. A
kind no entry lists, a bundle that failed, a refused resource or the bound
running out degrades to the plain `<a href>`; a link nothing settles is left
to the door, whose 404 in the owner's words beats a wrong page. A **message**
keeps the universal href too (its kind has no page of its own): the door asks
tavla where the key lives (`slepau/tavla/src/conversation/view.rs::conversation_holding`) and answers the 307
that opens the shell on that chat **at that message**
(`/app/tavla?c={id}&n={key}`), which the client reads back as a jump
(`web/apps/tavla/lib/link.js::node_in`, `web/apps/tavla/lib/landing.js`).

It mounts through the `resolve_links` action on chunk's pages, and a link
that resolved is repointed to where its kind *lands* (`landing_of`: chunk's
well, tavla's room, kurji's stage) — which is what keeps a link in a note in the
shell (SHELL-4).
**Search rows do not come through it** (SHELL-4, rebuilt 2026-10-11): a row's
`href` is its landing *before it is drawn* (`@utils/resolve`'s `row_landing`,
from the app the hit came from and the id's shape), so there is no verdict to
wait on and no race to lose — the old dressing repointed a `/x/{id}` a moment
later, and a click that arrived first threw the page away. The rows are plain
links; the shell's delegator does the move.

## The front door — the island where the machine shows whole

- **Guest door** (`home.html`, static): gears hero, the pitch scroll,
  `run.html`, `what.html`. Unchanged for guests, invisible to members.
- **Home island** (`/app`): the machine, hero-sized and alive, then:
  - **safety, one line when green** (`Safety.svelte`, on the `status:read`
    capability, not a role). **Always one line**, amber and red included: a
    fresh box is amber its whole first day, so pre-expanding teaches the eye
    to skip the strip. vreji's headline *is* the reason (`docs/ui/vreji.md`,
    "Home demotes, vreji absorbs").
  - **conflicts**: `GET /chunk/conflicts` — the caller's own live copies,
    zero renders nothing. A strip here, not a chrome badge: a live badge
    would hold `/chunk/stream` open on every page.
  - **family line**: the people's faces and names, and the boxes as the
    federation map's marks; an admin's carries `N waiting` and doors into
    auth's panel, a member's is inert. The exit hatch is on the account page
    (`docs/ui/chrome.md`, "Relocations").

## Interiors — what each island is like inside

### The vocabulary

- **Arrival.** An app that "drops you in" opens with a jump cut; the fix is
  never a splash screen, it's opening on the right question — *what does the
  database contain?* (an inventory dump), *what's the state of my world?* (a
  verdict) or *what was I doing?* (a resumption). A dump is usually wrong.
  **Genre** sets the room: each slepau owns a noun, the noun the room, the
  room the opening.
- **Verdict-first.** Overview first, zoom and filter, details on demand; the
  menu is never the headline.
- **Scent.** Cues that tell you what's behind an item before you click —
  name, kind, date, lineage; **rhythm** is scent at grid scale, because equal
  weight everywhere makes the eye wade. **Teleport vs. travel**: landing *at*
  a thing but not *in* its place strips context, and reveal-in-place restores
  it. **Decaying scaffolding**: teaching appears at the gesture and dissolves
  with demonstrated competence. **One truth, one place**: two indicators for
  rungs of one ladder force a diff — merge to the deepest satisfied rung.
  **Ambient vs. glanceable**: a tint suits sustained states, a glyph you check
  suits rapid open-edit-close.

### Show, don't tell

A screen says things with form — the picture, the shape, the size, the
position, the colour, the motion, the arrangement itself — and spends words
only on what a person must actually read: a name, a date, a sentence they
asked for, a refusal's reason, a number they came for, the one teaching
sentence at the gesture. Text as decoration, as status, as explanation, or as
a label repeating what the visual already says is **noise**; the fix is the
carrier that means it, never a better sentence. Glyphs are not automatically
better — a symbol nobody can read is noise in another costume — so the test
is whether the person *sees* the meaning without reading. The worked example
(the owner's ruling, 2026-09-25): a grid cell with no picture shows its
**own** placeholder — the kind's glyph and a quiet motion cue, the motion
separating *coming* from *won't come* — never the browser's broken-image mark
with the file name as `alt` (`docs/room.md`, "A derive is not a failure").

### The chat's own silence — tavla

**In tavla the only words on screen are the conversation itself** (owner,
2026-09-27): "the only words to appear in tavla should be the user's
conversations and lyra's answers." It is §Show, don't tell at its strictest,
and it is one app's rule, not the machine's.

Data stays: people's names, a chat's title, the last line, numbers. **The day
is said once** (the owner's ruling, 2026-09-28): a **row**'s time is a
**date**, never a relative phrase — `09:59` today, `Yesterday`, `Mon`,
`12/08` — with the absolute instant in the `<time>`'s `title`
(`web/apps/tavla/lib/time.js::stamp`, `time.test.js`), while a
**conversation** says the day between the days — a label above each day's
first message (`Today` / `Yesterday` / the system's own short date,
`day_label`) with the same words **sticking to the log's top** while a hand
scrolls back and retired five seconds after the last scroll (`Log.svelte`) —
the standee is a zero-height flex row, so its item **keeps its own height**
(`align-items: flex-start`): the plate is the words' own box and nothing else,
never a strip of padding with the day hung out of it (the owner's eye,
2026-09-28, over a photo) — and the log pays **no top padding**, because a
sticky `top: 0` resolves against the scrollport's content box while the
scroller clips at its padding box: that padding held the plate exactly that
far below the line the words vanish at, and the stuck day read as detached
from the top (the first row's breath is the day label's own `margin-block`
start) —
and the messages under it carry their **clock time** alone (`time_of`, the
device's own hour cycle: a message's line never says `Yesterday`; the
relative phrase and the absolute instant stay in its hover) — **stated once per
burst**: one voice's messages under a minute apart share one clock, standing
above the burst's first message, where nine clocks for one quick back-and-forth
were a jumble (`web/apps/tavla/lib/runs.js::time_marks`; a new voice, a real
pause, the next calendar day, and a message the device still owes each open a
burst of their own) — and **who said it stands in that same row** (the owner's
ask, 2026-09-28: *on a new message in a group chat can we have the person's
face/name show up in the same row as the clock*): where a name is owed — a
room's run head, the one place `lib/rooms.js::person_name_owed` / `box_name_owed`
decide it, and never a pair's — the speaker's disc and name stand beside the
burst's clock as one line, `[face] sara  14:32`, drawn by the same component that
owns the time's slot (`MsgSlot.svelte`). **And her work stands in that row too**
(the owner's ask, the same day: *fold the clock on the left side so it sits on the
same row as the thinking and lyra's icon*): the clock — with the name before it
in a room — on the left, her strip after it, and the opened ledger wraps onto a
line of its own, the row's full width, under the two (`index.scss`,
`.msg .head`). **Her work is one line at the answer's
head** (the owner's ask, 2026-09-28: *tool calls should be shown in the UI inside
any thinking* — a call is *just the model doing stuff before giving you a final
answer* — and *reasoning should be shown only when
asked/clicked/tapped*): her thinking and every call it led to fold into
`Work.svelte`'s strip — a mark, the box's own word for what she is doing right
now (a call's name while one runs; `processing` from the send until the model's
thinking arrives, `thinking` while it does — the owner's ask, 2026-10-04: *put
something here like thinking so the user has something … while she's thinking*,
then *maybe it should say `processing` instead of thinking (when we haven't
received any reasoning yet from the model no)*), and two numbers, how long the
turn took and how many calls it made — which
opens on a tap into the **ledger**: every thought and every call in the order
they happened (`lib/work.js::ledger_of`), each row one tap further from the raw
call and the raw result. **A tick, not a turn — and the tick is the gear's**
(the owner's ask, the same day: *can we not have the gear running constantly
while lyra is answering, just 1 tick at message send, and 1 tick on lyra
finished replying*, with its rider *don't tick the gear for seen req/responses —
the user didn't actually do anything other than open the chat*): tavla's socket
quiets the turn's own streaming pings (`store/views.js`, `quiet_resources` — the
box pings `conversations/<id>` four times a second while she answers, to say
*pending grew*), so the two ticks left are the send (a write) and her answer
landing (the finishing save pings the drawer's own resource, the bare
`conversations`) — exactly the two the owner named; the seen/read write says
`quiet: true` already (`store/room.js`). **Beside her icon, motion says coming**
(the owner's report: *I can't really see any spinner next to her icon while
she's reasoning — it just looks like a circle*): while she works the strip
carries the house's spinner, and her `✓` beats once as the answer lands — on the
device that watched it land (`store/views.js::landed`), so a reload or a chat
opened later ticks nothing. **A folded ledger costs the render nothing**: closed,
none of her thinking or her calls is in the DOM, and neither is it even walked
(`Work.svelte` builds the ledger on the frame the fold opens). **Closed, the strip wears no plate** (the owner's ask:
*the way that reasoning strip doesn't nag is taking off that background*): lower
opacity on the wall, lifted under the hand and while it is open — the opened
ledger is the one thing there with a ground of its own, because raw thinking
over a wall is a smudge. The words the closed strip may carry are the box's own
(a tool's name, the state's own names `processing`/`thinking`, the way a chat's
title is the box's own), and the opened ledger may name its items, being a
surface a person deliberately opened. **Her words
are not work**: what she says between two calls is her answer's own prose and
stands in the flow, a paragraph apart from the answer that follows it. Nothing
here is re-decided by a settle: the fold is held by the message's place in the
log (`App.svelte::work_at`), so a ledger opened while she works is still open on
the saved answer; and the turn's length is the box's own two stamps subtracted
(`store/views.js`) — never a device's clock, and no number at all on a turn
this device did not watch. **The drawer is
the two destinations, then chats**: it is one switcher over two partitions by
who you are talking to (`lib/rooms.js`) — **People**, the household, one row
per person always standing (`row_title`: a pair the person, a group its own name
where it wears one else its people)
with a fresh draft where there is no channel, **every chat in the one list by
its newest message** (the owner's ask, 2026-09-28: *order the chats on the pane by
most recent at the top, same as conversations with Lyra*; on a **phone** the list
is drawn the other way up — oldest first, so the newest chat stands nearest the
thumb, and it opens at its floor — the owner's ask, 2026-10-05:
`lib/rooms.js::thumb_rows` and `lib/pin.js`; a person you have never
spoken to has no stamp and stands under the chats), and **Lyra**, the box's own
threads, each reading its own name. Each tab has its own floor: `New group
chat` at People's (a group is started by picking people, `NewGroup.svelte`)
and her fresh-thread row at Lyra's — one face, the words, and nothing else. A
state, feedback and acts are mark, shape, colour and motion: a pulsing
placeholder while the box's list is still coming, the same pulse stopped and
amber when it cannot be reached, a struck magnifier for "nothing matches", a
paper plane for Send, a square for Stop, a clip for Attach — the words live in
the `title` and the `aria-label`, one hover or one tap away, and **every mark
is drawn**: a path or a stroke in the app's own stylesheet, never a dingbat or
an emoji, whose glyph and colour belong to whatever font the device happens to
have. The chat list carries no day headings; the rows' own dates do that work — the log says its days once,
above each day's first message.

**The boundary, so it is not over-applied.** A surface a person *deliberately
opened* may name its items — a screen's head (`Chat settings`), a menu's items
(`Settings`, `Select messages…`), a field's placeholder (`Search chats`,
`Message…`). Words read at the moment of use are fine; words standing in the
flow are not. **A failure is never silent**: its mark must be one you cannot
miss, with the words a `title` away — a refused search or roster keeps its
sentence, and a refused `PATCH` says its sentence where the act was
(`ChatSettings.svelte`).

Two surfaces are the owner's own earlier calls and keep their words: the
effort mark's level word and auth's desk sentences (the latter now one
sentence — the owner's ruling, 2026-09-28: *just "nobody's waiting on you"
instead of talking so much to just say there's nothing happening*, so the desk's
empty state is that line alone and its two quiet rows are gone; `Desk.svelte`).
**Where the effort control stands is the room's own business** (the owner's
ruling, 2026-09-28): it is one component (`Effort.svelte` — the rungs, the
tick, the menu, and a finger's larger metal), the box's own threads keep it in
the header (`lib/rooms.js::box_thread`), and **a room with people she answers in
wears it on its settings screen** instead, as a named row (`Thinking`) at that
body's foot, beside her place — the header there carries a title and the `⋯`, and
a setting touched once does not need to stand there all day. **It comes and goes
with her checkmark** (the owner's ask, the same day: *effort should show up
dynamically when lyra answers is checked*): the gate reads the tick on screen,
not the room's saved flag, so a room that answers nothing asks nothing about
thinking. A room she is
not in has no thinking to set, so neither surface draws it. **The warning band
that says the next reply re-reads the whole conversation is the dial's own, and
stands only where the dial is the header** (`box_thread` again — *this warning
shouldn't show up in people<>people conversations or group chats where lyra is
only participating*, the owner's ruling): in a room with people the same fact is
the control's amber ink and its tooltip, on the settings screen. **The message band has
landed as its own pass** (`lib/acts.js`, the human's own "lets do ii",
WhatsApp's shape): the time is the **clock a burst states above the message it
opens** (the owner's ruling, 2026-09-28 — one voice's messages under a minute
apart share their head's clock, `lib/runs.js::time_marks`; nothing stands
beside a plate any more, on a desk or on a screen you hold) —
`lib/time.js::time_of`, the device's own hour
cycle, and **never a day word**: the day is said once, above the day's first
message (the owner's ruling, above); nothing else stands under a message (the
`MsgLine` row is gone); the acts are behind the hand — a
small `⋯` at the message's own block's top corner on a desk (the side that faces
the middle of the conversation, ~10px out), a plain right-click, **a finger's
long-press on the message** (the app's own 450ms clock, and only where the
press is not prose: over words the platform's own long-press and its selection
stay — the press is classified at the hand, so the hold is never a coin toss
between the two), and the header's **selection mode** for asking one act of
several messages — in a menu that names its items; a
state takes the time's slot as a mark (a clock, a red `!`) with its sentence a
`title` away, and a failed send's `!` opens the acts that fix it (Send again /
Delete). **The right-click is the app's only where nothing is selected**: over
selected words it is the browser's own menu (Copy of the passage, Search the
web for it, Look up) and Shift+right-click is the browser's anywhere —
`web/apps/tavla/lib/press.js::opens_menu`, the one rule.
`web/apps/tavla/silence.test.js` pins the places that used to talk
and now don't.

**Character, and the one threshold that speaks** (the same pass): the pane
wears a **wallpaper** — the house's own marks (Send's plane, Stop's square,
Attach's clip, the queued clock, the pencil, the `!`, the acts beside them, and
plenty of plain geometry: chevron, corner tick, plus, ring, dot, spark, arc),
**packed** the way a doodle wall is: `web/apps/tavla/wallpaper.svg`, one 44rem
tile holding 576 marks, one per ~860 of its units (a touch airier than the ~690
of the wall it was measured against). The rule is the owner's rulings of
2026-09-28 — it has to
be a *wall*, not a scatter (*with items on the background so separated the
messages don't FEEL as good … look at whatsapp.svg … similar density wise, but
with our talebox and tavla's style instead*), it has to **fill the space**
without colliding (*items can't collide and should be spaced to fill all the
space*), and then the two words that settled it (*items are still colliding …
and yes please a little airier*, *MUCH better, just a tad bit airier*):
so every mark's claim is its **bounding circle**, no two come closer than their
circles plus their air (checked on the drawn tile: 7.7 of air at the closest
pair), and **one** tile does the whole wall — two tiles at two sizes are two
independent packs whose lattices drift against each other until one's big mark
lands on the other's. 44rem of tile keeps the repeat out of the eye's way: a
dense wall has no landmark to find twice, and a desk pane is barely one tile
wide.
It is painted **after the room's own name**, not the reader's — a hash of it
(`lib/rooms.js::room_hue_name`, handed to the pane by `App.svelte`): the other
person in a pair, a group's name (its people until somebody names it), and in
the box's own chat the name it was given **when that title was decided** — never
the first line it derived from — with the house hue until there is a name at
all. The same wheel gives every speaker their disc, and the tint of their plate
(`index.scss`'s `--voice`: their own paint mixed a whisper into the sheet's
`--speech`), so a room and the voices in it are one family.

It is worn **twice**: a
wash over the whole pane at six percent, which is where a hue actually reads,
and the marks themselves as an alpha mask — **seven percent, one number for
both themes** (the owner's calls, in order: *slightly less alpha on dark theme
only* for a while, then *tone the opacity of the background to 0.14*, which is
the light number and retired the dark exception, then — the wall lived with a
while — *0.07 for `::after`*: quieter than the *sparse* ground ever was, because
the packed wall is a texture the room is *in*, not a picture it stands on). The
finding behind the number's travels: at a
hairline's whisper the chroma of a stroke is diluted to nothing —
the marks read grey on the dark ground and past noticing on the white one — so
the wash is what carries the hue, and the wall is allowed to be this quiet. It
is furniture and never a message, so it carries no
words and no scene: the conversation stays the loudest thing in the pane. The
pane's two standing bars — the header over the chat and the composer under it —
wear a **translucent band** of their own (`--veil`: the ground with alpha, the
one house token that means "the ground, in front of the ground"), so the title,
the faces, the `⋯` and the tray read against a surface instead of against the
scatter, while the wall keeps showing through them faintly (the owner's ask).
**A fresh room wears no band on its composer** (the owner's report: *the new
chat with lyra looks a little strange with that background opacity in the
center*): that band is the composer's ground *at the pane's foot*, and a fresh
room centres the greeting and the box as one group, where the same ground paints
a floating rectangle — an empty room shows the wall. The
box's mark is **her lyre** — drawn in ink, `currentColor`, in the house's own
stroke vocabulary (`LyraMark.svelte`, the same 24-box and 1.7 as `PeopleMark`
beside her: **no plate and no hue of its own** — the owner's ask, 2026-09-28:
*can we make lyra's icon not be filled with a color* — because a fill stands
still while everything around it moves, and a row's hover, its lit state and its
being dimmed all reach a mark drawn in the ink it stands in). Her mark is the
same one in the drawer, on her fresh-thread row, among a screen's ticks and
beside her answers. A drawer row stands **one name**, and its leading mark says
who the chat is with: hers for a thread of hers, one disc for a channel with a
person — and **a stack of the room's own faces for a group** (the owner's ask,
2026-09-28: *how can we make the icon on the left panel show that it's a group
chat — actually show all the participants icons … in a way that won't read as too
small or busy*): at the row's own size, overlapped a little, the third face past
which the row says how many more — never a mosaic of fifteen-pixel discs, which
is the one thing the ask ruled out. **Whoever spoke last leads the stack** (the
same ask: *order top/bottom by whoever messaged last, animating their position
when a new message is sent and the order changes*) — ordered before the count,
so the freshest voice is always one of the discs drawn, with `animate:flip`
sliding a face to its new place and the leading disc painted whole.
`FaceStack.svelte` is that one component, and the header's line wears it too. **The chat header says who in faces, never in words** (the
owner's ruling, 2026-09-28: *faces YES, usernames no on that header*): the discs
beside the title are the people the room is *with*, and the names they were
spelled under are gone. **She is not one of those faces** (the owner's ask, the
same day: *in people<>people and group chats can we have the lyra icon show up
dim next to the ⋯ when she's participating instead of next to all the other
ppls icons*): she — who answers when named — stands dim (0.55) in the right
cluster beside the `⋯`, a mark whose name is `${name} answers here`, drawn only
where she is in a room with people (her own thread draws none: there the title
is her, and the dial beside it). And the box's own empty thread is the one place tavla speaks: her
mark, a greeting (`lib/greeting.js`, chosen by name and hour, never a
question) and the composer stand in the middle of the pane, the log's answer
shapes still in the DOM and quietly under the box — and the first message puts
everything back at the foot.

### The taxonomy

| slepau | owns | genre | arrival |
|---|---|---|---|
| chunk | **thought** — structured text, the graph | studio | resumption: *what was I doing?* |
| kurji | **matter** — bytes: images, audio, docs, binaries | warehouse | the counter: *find, drop, take stock* |
| vreji | **events** — what happened, when, by whom | observatory | the story: *does my box live?* |
| auth | **people** — identity, keys, invitations | front desk | the queue: *who's waiting on me?* |
| tavla | conversations | parlor | (when it lands) |
| rilti | **listening** — the shelf's grouping, the ranking, playlists, the log of what was played (`docs/rilti.md`) | the listening room | the ask: *what's next?* |
| lanli | **meaning** — derived, owns nothing primary | the librarian | (no door of its own) |
| dacru | nothing — it is a door, not a room | the drawer | (a mount, not a screen) |

- **chunk — the studio.** Opens right: the well is shaped by your own past
  activity. Ghost labels, reveal-not-open, ancestry as scent and the sync
  ladder folded into the chrome's honesty slot land as files are touched; the
  undo window is built (receipts, `/trash`, `/history/:id`).
- **kurji — the warehouse.** Not an album: most matter arrives and is consumed
  *through other apps*. The web grid is the **front counter**, dacru's mount
  the **loading dock**. The counter's three jobs are the UI: **find** (search,
  kind facets, time sections), **drop** (drag-and-drop anywhere), **take
  stock** (quota in the identity popover, an orphans filter — deferred).
  **Kind-aware cells** fix the grid's flatness; **Moments** is a lens inside
  kurji. It refuses file-manager features: no folders, no rename trees.
- **vreji — the observatory.** The safety verdict lives on home's strip; the
  caretaker's own room opens on the story, menu beneath as the zoom-ins
  (`docs/ui/vreji.md` owns it).
- **auth — the front desk.** Its home sorts by *what needs a human*: pending
  approvals first, expiring invites second, the roster last. The queue is the
  headline, the inventory the archive (`docs/ui/auth.md` owns it). lanli is
  not a room but a quality of every other room; no island gains a librarian
  door, an inbox, or a badge of its wants. A box with no mind bound
  (`models.*` unset) renders the deterministic floor it always had — timeline,
  kinds, names, told — and says nothing about a meaning it never derived:
  there is no silence-versus-refusal distinction, only *off* (no mind bound)
  and *failed* (a bound model that refused).

### The motion layer — atoms and gears

**Slepau means atoms, and the dots are slepau.** One particle vocabulary —
chunk's dot radius, its `0.1s × i` stagger, the easing family in
`web/common/optics/styles/home.scss` — with a dialect per island:

| island | the atoms… | reading |
|---|---|---|
| chunk | drift inward and cluster | a thought forming |
| kurji | settle into a grid | matter finding its shelf |
| vreji | stream past, each leaving a mark | time, recorded |
| auth | pair — two arcs meet, a link closes into a ring | the handshake |
| tavla | alternate sides | conversation (later) |

**Two altitudes, one meeting point.** Atoms say *what this app does with your
stuff* and live at each island's **thresholds** — guest-door hero, empty
state, loading moment. Gears say *how the apps mesh* and live at the seams;
they meet in one place, the mark. A gear is what atoms look like from the
system's altitude; they never literally morph. Thresholds only is the
discipline — inside a working screen the animation answers nobody's question
(rule 2).

### The gear dive — entering an island

Tapping a gear pushes the camera *into* it — a container transform, a push-in
with a match cut — and absorbs the lazy import's latency. The push-in
(0–400 ms) scales and translates toward the gear's centre, a tilt ramping
toward ~45–50° that *never completes* (90° would ask the flat SVG to be a
cylinder), the machine turning throughout. At ~400 ms the gear's face becomes
the stage; from 400–1000 ms the island's **dialect** plays in its hue while
the island mounts behind, onto its *real first screen*, never a splash.
Leaving reverses it, without atoms.

**The traps, named:** a CSS transform on an SVG rasterizes at layout size then
scales the texture (mush at 10–20×), while animating the `viewBox` re-renders
crisp but pays paint per frame — likely a hybrid; **one clock** — dive
progress advances on the *same* rAF loop as `--phi`, never a parallel CSS
animation; `prefers-reduced-motion` → crossfade; 3D transforms differ under
Tauri, so acceptance runs under `app stack --bundled`. A cross-island link
never tapped a gear: it swaps behind the shell's slab (`@stores/cover`),
playing the arrival's dialect — a loading moment is a threshold.

## Federation, made visible — one map, one morph

How the family — boxes, households, pens, copies — becomes something a person
can *see*, and what a tier is. A tier is **not** a permission level: it
derives from the caps a box holds, which map one-to-one onto **which keys that
box ends up holding**; no permission table exists in the tree, and the UI must
never imply one.

| Tier | Holds | Therefore can | By link? |
|---|---|---|---|
| Blind | the doc + the root public key | hold and verify ciphertext; read none of it | yes |
| Member | + the family key | open what it holds, serve reads | yes |
| Root | + `root.k` | mint ids and sign the doc | **no** |

**Root** is the box holding the pen for the family's constitution: every
ceremony signs epoch+1 with it, its public half is the trust anchor every
joining box pins, and the epoch fence is how anything is revoked. Root implies
member, and the secret never travels — a second root-tier box gets it from the
recovery kit, in person, or it does not get it.

### The one visualization

**The placement doc is the state; an epoch is a transition.** So there is
exactly one visualization — a map of the doc — and every ceremony is that same
map morphing from epoch N to epoch N+1: one renderer plus a diff mode, never a
family of diagrams. `web/common/comps/FedMap.svelte` draws it and the geometry
is `@utils/fed_map`, so the constraint that makes the morph mean anything is a
test — `fed_map.test.js` holds "the same doc always draws the same picture,
and inserting a node moves the others predictably". Two data sources, one
renderer: the real doc from `GET /auth/fed` (no new endpoint) and a fictional
example doc wherever teaching happens, so the picture cannot drift from the
truth. Six marks, total: a box; its tier (the window lit holds the family key,
dark holds but opens nothing; root adds the pen nib); its household's plot;
weight as radius; a mobile's dashed tether; copies as filled dots, a dashed
empty socket for a copy that should be there and isn't. Household hues carry
**identity** (the FNV-1a → hue wheel the user marks spin); the tones carry
**state** and never rotate — and motion only happens on a real transition or
an explicit *show me*, so no JS still leaves a readable static picture.

The morph's data is `flip`'s `dry_run`, which answers with *what the next
state would be, without doing it*; approving a join is computed client-side
from the grant the admin is looking at, and the root hand-over was built with
its own `dry_run`. The map takes a `focus` prop and dims everything that is
not the answer — standing still, nothing; a join, the box and its household; a
pen move, the pen and the two boxes it crosses; pins, the pinned marks;
safety amber/red, one address's copies and the gap.

### The teaching loop

The one scripted animation, on `/app/fed/how`: a photo lands and is sealed
into two households; the shed's box goes dark — *1 copy, 1 household, not
safe*; the pool places a third copy at the cousin's and it is green. Six
seconds, no words, played once when scrolled to, with a replay control.

**Where it appears**, by value per byte: **A** the `/app/fed` empty state, the
example map small; **B** the top of the federated page, turning
`Copies: 3 across 2` into something you can see; **C** `/app/fed/how`, the
long form that pays for itself by shortening the ceremonies; **D** the guest
door, below.

### The guest door

`web/apps/talebox/GuestFed.svelte` is a still of the example plus the trust
sentence — *"Your photos live on your boxes. Your cousin's box can hold a copy
it cannot read."* That is the best argument the project has; the page does not
move, the component travels. No page mounts it yet.

### Root is not a link — the hand-over ceremony

`root.k` cannot travel over a link: approving writes a document saying that
box may sign, while the thing that lets it sign has to be carried there by
hand. So **root comes out of the picker** — only deliverable tiers are offered
(`by_link`) — and the in-person carry gets its own ceremony, `/app/fed/root`,
a section of `/app/auth/fed`: only member-tier boxes, says the truth first
(signing sends nothing), and the safe path is a hand-over — one signer before,
one after. A second signer is the same split brain as a flip's, behind a typed
attestation, and the last signer cannot step down. The endpoint is
ceremony-shaped, not a generic cap editor. Still owed here: the
`app stack --bundled` webview pass for the map and `/app/fed/how`.

## The revamp, per app

What each island sheds (its private copies of system concerns) and what it
keeps or gains; the destroy contract applies to every row. **chunk**: its
second login page, its drawer wrapper, private Ctrl-F, the `Apps.svelte` name;
keeps its views and `Conflicts.svelte` as **the** inbox, badged by the chrome.
**kurji**: its `Drawer.svelte`/`User.svelte` near-copies; the quota card moves
into the identity popover. **auth**: ad-hoc role colors and the ceremonies'
long theory (→ `/app/fed/how`); its state-aware home stays, and it gains the
federation map. **vreji**: island; the truth the safety line reads. **samn**
and **zarci**: not islands — `optional`, off the front door, standalone doors;
the store is not in the default web build either (`web/targets.js`), so its
page rides only the demo road.
**login**: not an island — the threshold, crossed before the shell exists, and
**achromatic**. **emojis**: its picker already lives at `web/common/comps/Emojis.svelte`.
**talebox**: the guest door, the shell entry and the home island.

### Cross-cutting chores

Folded in as files are touched, and all done: the `login?path=` URL is built by
one helper (`login_href()`/`login()` in `@utils/utils`); the profile photo
lives in auth's `Account.svelte`, not chunk's; and the drawer's user card lives
once, in `web/common/comps/Drawer.svelte`.

## What this refuses

- **A hard mono-SPA** — one eager bundle, one Svelte tree; roots and lazy
  islands or nothing.
- **Killing the standalone doors** — killed on purpose: what sank things was
  every app living in two mount contexts.
- **Gears as decoration**, and **a guest-visible "log in to see more"** —
  untappable, unlabeled or state-dishonest gears don't ship in the chrome.
- **A cross-app inbox framework**, a **dashboard**, a **force-directed
  graph**, a **second visualization per ceremony**, **ambient motion**, a
  **glossary**, **atoms on a working screen**, **atoms morphing into gears**,
  a **second clock**, a **file manager in kurji's counter**, an **album app**.

## Sequencing — each step pays alone

1. **Hue playground** — built and harvested: `web/apps/play/hue.js` holds the
   one recipe table, its defaults are the locked values, `Copy CSS` emits the
   shipped shape, and `hue.test.js` holds the two files token for token.
   **`/play/gears` is the same bargain for the chrome's motion, and it is where
   anything that moves must settle first** — its knobs tune the *shipped*
   components (`Chrome`, `Gears`, `Serration`) and its readout prints the
   object to paste back, so the page can go once the knobs stop moving. The
   serration's bend (`@utils/serration`) is the current occupant.
2. **Shell skeleton + registry + home island** — built: chrome masthead,
   router, whoami bounce from `home.html`.
3. **The gear component, rebuilt** — built: computed n-gear layout, live
   states, in the chrome and the guest hero.
4. **chunk the first island** — built: the destroy contract, socket
   refcounting, login page deleted, drawer folded into the chrome.
5. **kurji follows** — built: two sockets refcounted on one page.
6. **Home island strips** — built: safety one line, conflicts badge, family
   line, export link.
7–8. **Search overlay; `Resolve.svelte`, local-first** — built: search
   generalized from chunk's, scoped-then-widen; `Resolve` phase 1 (the 307
   phase is moot).
9. **vreji, samn, zarci adopt** — done. Two things it settled: **an island
   gates itself** (behind its own door it asks who you are against its loading
   screen; through the shell it carries `web/common/comps/Gate.svelte`), and **the
   registry went lazy for real** — every island a true `() => import(...)`,
   the shell's sync JS ~33 KB.

Validation: `agent web`; the guest door diffed logged-out (byte-stable);
`nginx check` when `routes.toml` moves; `app stack --bundled` for anything the
shell touches; cold-build before trusting a registry change.

## Owed

**The surface's open findings**, folded from the dated audits this sweep
deleted, one line each: id, what, where. A finding whose fix landed is marked
**fixed** and stays only so a reader knows the id's fate; the rest are open.

**kurji's room, the Library and the dacru seam** (audited 2026-09-21; all open):
- **K1** Library hides that a narrowing isn't saved; tab/`+`/leave drops it — `web/apps/kurji/Room.svelte`
- **K2** naming the Library mints a view that isn't the question you were looking at — `web/apps/kurji/views.js`
- **K3** the mount's view-dir order is arbitrary and duplicate names wear two faces — `dacru/src/kurji.rs`
- **K4** a `by-date` view with an "added"/"changed" clock groups by taken→created at the mount — `dacru/src/kurji.rs`
- **K5** `mv` into a view is promised in `docs/kurji.md`'s parity table and refused `EPERM` in code
- **K6** a view can be invisible at the mount by name — `slepau/kurji/src/views.rs`
- **K7** no push to the mount: a 10 s poll, and `forget()` has no production caller — `dacru/src/kurji.rs`
- **K8** the mount's root is the counter, not the Library, so "everything you own" has no face — a decision — `dacru/src/kurji.rs`
- **K9** `.status` and the app can report different counts — `web/apps/kurji/views.js`
- **K10** dead and dormant code: `FRESH_NAME`, the `datetime` scheme — `client/src/counter.rs`

**kurji's read side** (audited 2026-09-21; K1–K4 fixed 2026-09-22, live in `docs/room.md` and `docs/kurji.md`):
- **K5** still-crossing records are counted, folded and never drawn — `web/apps/kurji/Room.svelte`
- **K6** "still asking the librarian" covers folders and mtimes, and never ends — `web/apps/kurji/engine.js`
- **K7** dropping into a Closest view reshuffles the grid — `web/apps/kurji/views.js`
- **K8** a 40-file drop says nothing for minutes — `web/apps/kurji/Room.svelte`
- **K9** deleting during an upload reports the upload's success — `web/common/utils/utils.js`
- **K10** governed album reads fill in silently — `web/apps/kurji/albums.js`
- **K11** Flat and By date can read as one screen; Closest drops dates silently — `web/apps/kurji/views.js`
- **K12** the order comes from dates the screen never says are guesses — `web/apps/kurji/librarian.js`
- **K13** a phone's empty view says "drop a file here" — `web/apps/kurji/Empty.svelte`
- **K14** the lightbox has no delete — `web/apps/kurji/Details.svelte`
- **K15** Back leaves the photo *and* the library — `web/apps/kurji/Inspector.svelte`
- **K16** nothing in the tree opens without a mouse — `web/apps/kurji/TreeBox.svelte`
- **K17 fixed 2026-09-22**: `sizes` on a phone, the video tile's key, the Attic's dead retry, `tree.js`'s wording, `Scrub`'s dropped bar (`web/common/utils/media.js`); `InlineMedia`'s eager tile was reviewed and kept

**The shell** (audited 2026-09-21; SHELL-1–5 drilled to brief depth):
- **SHELL-1** no visible door: an invisible corner hitbox, a resting chrome with no readable name — `web/common/comps/Machine.svelte`
- **SHELL-2** identity and the way out are unreachable from an island — `web/common/comps/Identity.svelte`
- **SHELL-3** every crossing costs ≥1.06 s; revisits should be instant — `web/apps/talebox/shell.js`
- **SHELL-4** a shell search hit leaves the shell — **built** (rebuilt 2026-10-11):
  a row's `href` is its landing *synchronously* (`@utils/resolve`'s
  `row_landing`, from `hit().app` and the id's shape), so the shell's own
  delegator moves it in place and a document load is impossible whichever row
  the hand reaches (`@utils/search`, `@comps/Search.svelte`); a row nothing can
  land in the shell — a message, an id no island claims — keeps the universal
  link and says so on the row. Notes' prose links still resolve through
  `resolve_links` and are repointed by `landing_of` as before. **A media hit
  lands on kurji's stage now** (`/app/kurji/k/{id}`, `web/apps/kurji/Record.svelte`),
  so the raw-bytes page is gone for every media kind the viewer draws —
  `web/common/utils/resolve.js`
- **SHELL-5** an `/app` URL the shell cannot honour shows a different room — `web/common/stores/registry.js`
- **SHELL-6 fixed 2026-09-21**: Back closes search — `web/common/comps/Search.svelte`
- **SHELL-7** the launcher is announced as an empty dialog and Tab walks out of it — `web/apps/talebox/Shell.svelte`
- **SHELL-8** login won't pinch-zoom and its fields have no labels — `web/apps/login/index.html`
- **SHELL-9** a cold deep link shows an empty coloured screen — `web/apps/talebox/shell.html`
- **SHELL-10** notifications are silent to assistive tech — `web/common/comps/Notifications.svelte`
- **SHELL-11** coming back to an island drops you at its front door — `web/common/stores/registry.js`
- **SHELL-12** the prose half of the pitch/`side` drift died with this sweep; the code's `side` default mismatch stands — `web/apps/talebox/Shell.svelte`

**The non-kurji surfaces** (audited 2026-09-21; vreji was sound, its one defect — the loop outliving the room — fixed):
- **C1** chunk's default editor throws on open, so tapping a note does nothing: a create's `init` versus the store's `init_with` — `web/apps/chunk/comps/FieldEditor.svelte`
- **T1** tavla's ✕ deletes a message for the whole room, no confirm, no authorship check — `web/apps/tavla/UserMessage.svelte`
- **Z1** zarci's checkout has no handler · **Z2** the cart seeds one item and forgets on reload · **Z3** product photos come from someone else's server · **Z5** the standalone doors have no way home or sign-out — `web/apps/zarci/Cart.svelte`, `web/apps/samn/Index.svelte`. The store is not in the default build (owner, 2026-10-04) — these are the demo's surfaces, carried only by `build web --all`.
- **T3** tavla's room never says the bot answers only when named · **T5** an upload failure is a tooltip — `web/apps/tavla/App.svelte`
- **C2** chunk's card halves are invisible on touch · **C3** a field save never reaches the chrome's tick · **C4** a new note needs the box · **C5** a dropped socket is "Not saved" and never retried
- Fixed since: T2, C6 — the notes list is routed (`web/apps/chunk/pages/Views.svelte` imports `Notes.svelte`; the row had named `Well.svelte`, which never imported it) — and the S/V/E/P families, whose defining audits were deleted on 2026-09-26 (`docs/readme.md` §Folded and deleted).

**chunk's editor** (audited 2026-09-23): **CH-1 fixed** (a create's seed no
longer counts as typing) · **CH-2 fixed** (`fields` is exported, so the preview
follows) · **CH-3 answered** (the raw door stays on every screen — the backdoor
from any device — and the `id:` line is that door's own block) · **CH-4 fixed**
(`keep_value` guards the body) · **CH-5 fixed** (the draft retires when the
view lands) · **CH-6 partly owed**: the pane is a device setting now, but the
two icon-only toggles still say nothing on a phone — `web/apps/chunk/pages/Edit.svelte`.

**the room's feel** (measured 2026-09-22 at 12 and 449 records): **FEEL-1
through FEEL-9 fixed** in the 2026-09-22/23 waves (`docs/room.md` records
each) · **FEEL-10, FEEL-12 no action**, named so they stop being suspects ·
**FEEL-11 closed** 2026-09-22 (K4's one-liner). Still owed from that ground:
the client's `warm_many` warms nothing (a drop's warmth is the server's), and
the dev-profile `opt-level` decision — a dropped 4032×3024 JPEG's derive costs
seconds unoptimized, 0.11 s at a whole-profile `opt-level = 1`
(`slepau/kurji`; the owner's call).

**the librarian seam** (audited 2026-09-21): **L1 fixed** 2026-09-22 (the
filing line rides lanli's own `last_sweep`/`last_pass`, its trigger the
ingest) · **L5 fixed** (the Inspector's tell posts `/correct` for a word the
box knows) · **L7 fixed** ("reading" is the person's word) · **L9 fixed in
`docs/lanli.md`**. Owed: **L2/L4** the rail's count ("my records") and the
librarian's (the box's unique hashes, never dropped) are different populations
read as one kind of number — `web/apps/kurji/Rail.svelte` · **L3** a rail chip
doesn't say whether its word is a rule, a told word, or the box's guess —
`web/apps/kurji/rail.js` · **L6** Library and librarian are one letter apart —
`web/apps/kurji/Tabs.svelte` · **L8** "N faces someone put a name to" is not
faces — `web/apps/kurji/rail.js`.

**the rendering grammar** (measured 2026-09-22, docs only; the shared-scale
decision is the owner's): **R1** the element layer's button margins leak into
every component's rows — the "gaps" (`web/common/optics/styles/water.css`) ·
**R2 fixed** (the modes row fits the rail's floor) · **R3** no type scale (39
`font-size` values over 303 declarations, the top three all meaning "small")
and no space scale, with **R12** leading inherited rather than chosen — one
five-step fold and one lead token set are the owner's call (`water.css`) ·
**R4** the flat/tree controls are two controls for one axis, neither level
(`web/apps/kurji/Field.svelte`) · **R5** the builder needs a middle display
tier (partly answered by the sheet pose: `web/apps/kurji/Room.svelte`) · **R6**
896 vs 900 make one screen contradict itself (`web/apps/kurji/Details.svelte`)
· **R7** text that can never ellipsize and rows that only push — the 227-row
sweep took part, the guard rule is owed (`web/apps/kurji/Details.svelte`) ·
**R8** four glyph vocabularies and fixed pixel sizes beside fluid words — one
`em` icon token (`web/common/optics/styles/index.css`) · **R9** numbers in JS
that must match CSS (`web/common/comps/SlabBar.svelte`'s `fits`) · **R10** 64px buttons on a
phone (`index.css`) · **R11** auth and login have no width query at all
(`web/apps/auth`, `web/apps/login`).
