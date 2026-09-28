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
  **Entering an island is a dive into its gear.**

## Color — one hue, small offsets

One family-configurable **MAIN hue**; each island sets only `--hue-offset`,
and every colour derives in OKLCH, so islands differ in temperature, never
legibility. The palette was chosen by eye in the `/hue` playground and is
locked: `hue: 150`, ground chroma `0.024`, accent `0.2`, offsets auth +15,
chunk −15, kurji +30, vreji −30, samn +45, zarci −45 (talebox, login and
emojis sit on the main hue). The tokens live in
`web/common/optics/styles/water.css`; `web/apps/play/hue.js` holds the locked
defaults and `hue.test.js` holds the two files token for token.
`--tone-ok/warn/bad` never rotate — green must always mean safe. kurji is a
**darkroom** (`dark: true` puts `.darkroom` on `<body>`).

## Search — one overlay, scoped by island

`web/common/comps/Search.svelte`, mounted once by the shell: Ctrl-F anywhere
in it, or the field the launcher shows — closed, it costs no pixels. It opens
scoped to the island you stand on when that island has a source, and one tap
flips to everything. Sources are declared in the manifest and loaded lazily
through the `island.js` seam, so the guest door's bundle is untouched; every
row is an `<a href="/x/{id}">` and results group by app. The rules — scope,
grouping, the cursor, which ask counts — are `@utils/search` under
`search.test.js`. Back closes it the launcher's way (push on open, `popstate`
reads it — SHELL-6, fixed 2026-09-21).

## Resolve — content intertwines, not just navigation

`web/common/comps/Resolve.svelte`: give it any `/x/{id}` and it asks the
registry who renders that kind, lazy-loads that island's inline view through
the `island.js` seam, and renders it in place — media inside a note, a note
inside another note. The kind is the id's shape (`@utils/resolve`, tested
without a DOM); a kind no entry lists, a bundle that failed or a refused
resource degrades to the plain `<a href>`. It mounts through the
`resolve_links` action on chunk's pages; the 307 phase is moot.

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
and the messages under it carry their **clock time** alone (`time_of`, the
device's own hour cycle: a message's line never says `Yesterday`; the
relative phrase and the absolute instant stay in its hover). **The drawer is
the two destinations, then names**: it is one switcher over two partitions by
who you are talking to (`lib/rooms.js`) — **People**, the household, one row
per person always standing (`row_title`: a pair the person, a group its
people)
with a fresh draft where there is no channel, and **Lyra**, the box's own
threads, each reading its own name. Each tab has its own floor: `New group
chat` at People's (a group is started by picking people, `NewGroup.svelte`)
and her fresh-thread row at Lyra's — one face, the words, and nothing else. A
state, feedback and acts are mark, shape, colour and motion: a pulsing
placeholder while the box's list is still coming, the same pulse stopped and
amber when it cannot be reached, a struck magnifier for "nothing matches", a
paper plane for Send, a square for Stop — the words live in the `title` and
the `aria-label`, one hover or one tap away. The chat list carries no day
headings; the rows' own dates do that work — the log says its days once,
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
effort mark's level word and auth's desk sentences. **The message band has
landed as its own pass** (`lib/acts.js`, the human's own "lets do ii",
WhatsApp's shape): the time is the **clock time beside the message's plate, on
the
side that faces the middle of the conversation** (the human's later ruling —
outside the bubble: left of one on the right, right of one on the left, in the
lane an answer's column keeps at its inner edge; a media-only message wears it
on the band's own corner, and a screen you hold, with no room beside a plate,
keeps it in the plate's corner) — `lib/time.js::time_of`, the device's own hour
cycle, and **never a day word**: the day is said once, above the day's first
message (the owner's ruling, above); nothing else stands under a message (the
`MsgLine` row is gone); the acts are behind the hand — a
small `⋯` in the message's outer gutter on a desk, a right-click, and the
header's **selection mode** for a finger — in a menu that names its items; a
state takes the time's slot as a mark (a clock, a red `!`) with its sentence a
`title` away, and a failed send's `!` opens the acts that fix it (Send again /
Delete). `web/apps/tavla/silence.test.js` pins the places that used to talk
and now don't.

**Character, and the one threshold that speaks** (the same pass): the pane
wears a **wallpaper** — `web/apps/tavla/wallpaper.svg`, the house's own marks
(Send's paper plane, Stop's square, the queued clock, the pencil, the `!`)
scattered seamless over a 22rem tile, painted as an alpha mask in the text
colour at five percent. It is furniture and never a message, so it carries no
words and no scene: the conversation stays the loudest thing in the pane. The
box's face is **her mark** — a lyre cut into a disc of the island's own hue
(`LyraMark.svelte`: one hue, not `UserImg`'s hash of a name, the same plate in
the drawer, on her fresh-thread row, in the header's faces, among a screen's
ticks and beside her answers) — and every drawer row stands **one face and one name**:
the box's hers, a person's their own disc (the roster's photo, else the mark
their name draws). And the box's own empty thread is the one place tavla speaks: her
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
  door, an inbox, or a badge of its wants.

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
| Root | + `K_ROOT` | mint ids and sign the doc | **no** |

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
and **zarci**: not islands — `optional`, off the front door, standalone doors.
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
- **SHELL-4** a shell search hit leaves the shell; a media hit lands on raw bytes — `web/common/utils/search.js`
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
- **Z1** zarci's checkout has no handler · **Z2** the cart seeds one item and forgets on reload · **Z3** product photos come from someone else's server · **Z5** the standalone doors have no way home or sign-out — `web/apps/zarci/Cart.svelte`, `web/apps/samn/Index.svelte`
- **T3** tavla's room never says the bot answers only when named · **T5** an upload failure is a tooltip — `web/apps/tavla/App.svelte`
- **C2** chunk's card halves are invisible on touch · **C3** a field save never reaches the chrome's tick · **C4** a new note needs the box · **C5** a dropped socket is "Not saved" and never retried · **C6** the offline notes list is imported but unrouted — `web/apps/chunk/pages/Well.svelte`
- Fixed since: T2, S1–S3, V1, E1–E2, P1–P2.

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
that must match CSS (`web/apps/kurji/Bar.svelte`) · **R10** 64px buttons on a
phone (`index.css`) · **R11** auth and login have no width query at all
(`web/apps/auth`, `web/apps/login`).
