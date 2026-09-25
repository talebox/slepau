# The UI plan — one machine, many islands

> **Status: built** (2026-09-07) — steps 1–7 and 9 of the sequencing at the
> bottom: the shell, the lazy islands, the hue, the gears, the home strips,
> every app an island, and the chrome's search overlay (chunk's Ctrl-F is
> the chrome's now). Step 8 is built in its first phase: `Resolve.svelte`
> resolves a `/x/{id}` locally — a note becomes a card, a media a tile,
> anything else stays the link. Its 307-following phase is moot — C4
> (2026-09-12, `c9129b9b`) deleted the page-level 307s: a foreign id
> resolves here or is an honest 404, and the only 307 left is a blob's
> holder. The per-app interiors are `docs/ui/interiors.md`, the
> chrome is `docs/ui/chrome.md`.

> The `talebox` app grows into the launcher — in the browser and as the
> installed app's home screen. — `docs/talebox_plan.md`, "Everyday UX"

This is the plan for the whole web surface: the front door, the shell
that makes nine apps feel like one system, and the revamp each app needs
to stand in it while still feeling like its own island. It supersedes
the first draft (`docs/ui/frontdoor.md`, since removed); the per-app inventory at the
bottom is the index future `docs/ui/` entries hang off. First of those:
`docs/ui/federation.md` — auth's map, and the one visualization the
whole surface gets. Second: `docs/ui/interiors.md` — one level down,
what each island is like inside: its noun, its genre, what its first
screen owes the person walking in — and the motion layer (atoms, the
gear dive) that carries them across the threshold. Third:
`docs/ui/chrome.md` — the seam between the two: what the chrome costs
per island, the launcher's shape on a phone, and the machine's
entrance. It revisits the deleted overlay below, with the reason
restated.

## The rules

The plan's principles, translated to pixels. Stated once, referenced
everywhere:

1. **Every element answers a question the person at that tier actually
   has.** Guest: *what is this, can I trust it, how do I run it?*
   Member: *open my stuff, find a thing, is our data safe, is anything
   waiting on me?* Admin: member + *is anyone waiting on ME?* An element
   that answers nobody's question is removed, not restyled.
2. **Silence over ceremony.** `Safety.svelte` is the house pattern: a
   capability-gated fetch that renders **nothing at all** when refused.
   No "log in to see more" teasers; the guest door stays byte-for-byte
   the guest door.
3. **One mechanism per job, and the deep screen lives with its data.**
   Conflicts in chunk, ceremonies in auth, logs in vreji. The system
   layer badges, links and embeds — it never re-implements. (Corollary:
   a view two apps carry copies of is in the wrong place — see the
   dedup table.)
4. **Green is quiet, red is the only loud color.** Holds for screens
   exactly as the plan's notification table holds for pushes. A healthy
   system is one line; detail is a tap away, not a default.
5. **Show, don't tell.** The screen says things with form — picture,
   shape, size, position, colour, motion — and words are only for what a
   person must actually read; a label repeating what the visual already
   says is noise. `docs/ui/interiors.md` §The vocabulary owns the term,
   `docs/ui/audit_noise.md`
   the audited offenders (all fixed 2026-09-26) and the load-bearing list.

## The shape — shell + islands

Today: nine Parcel entries, and crossing apps is a full page load into a
page that doesn't know the others exist. The intertwining has no home.
The fix is not a lobby in front of nine buildings; it's shared
architecture every app stands on.

**One long-lived shell page owns the system. Each app mounts inside it
as a lazy, isolated island.**

- **The shell** owns the chrome (gear mark, search, identity + honesty,
  badges), the top-level router, shared stores and socket lifecycles.
  It is a plain web page — static HTML + split JS bundles served by
  nginx or the binary's door like everything else; lazy islands are
  plain `import()`, a browser feature Tauri merely inherits.
- **An island** is one app's UI, mounted as its **own Svelte root**
  (`new App({target})`), not a component in the shell's tree. Svelte 4
  has no error boundaries; roots are the isolation. A throwing island
  cannot unmount the shell or its siblings — the shell catches, shows
  the island sank, offers reload.
- **The view registry** is the one file the shell reads: per app a tiny
  eager manifest — name, gear, hue offset, route prefix — plus two lazy
  imports: the island root, and inline views by resource kind. The
  registry powers **both** cross-app navigation and `Resolve.svelte`
  (below): moving between apps and rendering one app's resource inside
  another are the same mechanism.
- **The destroy contract** is the per-app revamp, given a precise
  meaning: an island must be mountable *and unmountable* — release its
  sockets, remove its global listeners, scope its stores. Today every
  app assumes it owns the page forever. This is the same discipline the
  Tauri shell needs; one investment, two payoffs. Sockets themselves
  move up a level: `SocketDB` instances become registry-owned,
  refcounted singletons, so crossing chunk → kurji doesn't tear down
  chunk's socket and back-navigation is instant. (The Tauri bridge
  already multiplexes chunk's and kurji's sockets on one page — this
  architecture is half-proven in-tree.)
- **Guest doors stay static MPA.** `home.html`, `run.html`,
  `what.html`, public `/page/{id}` — no shell, no requirement beyond
  today's. The split is not app-vs-app; it is *guest door vs. the
  system*.
- **The shell is the only member door.** (Revised — this plan first said
  "standalone doors survive", and the surviving doors turned out to be
  where every routing, bundling and Tauri-consistency bug bred: each app
  lived in two mount contexts, and the dual-homed entries are what broke
  Parcel's lazy islands. `app = true` in `config/routes.toml` is the
  contract now: the old member urls — `/chunk/app…`, `chunk.<host>/app…`
  — 302 to `/app/chunk…` from every door.) samn and zarci are the
  exception, deliberately: they are `optional` and not routed on the
  front door, so the shell's origin can't reach their apis — they keep
  their standalone doors and stay out of the registry.

Why this and not the two neighbors: the MPA's one real argument —
independent deployment — is a phantom here, because the web dist ships
as **one release artifact** already; and the hard mono-SPA's one real
hazard — blast radius — is solved by roots, not by page loads.

### Routing

One `routes.toml` edit, both consumers (the nginx flavors and
`web.rs`'s built-in door) pick it up:

- Front door path shape: `/app`, `/app/chunk/…`, `/app/kurji/…` all
  serve the **shell's** html, catch-all style, so refresh and deep links
  work with no new machinery. The shell router reads the path and mounts
  the island. The old member-door shapes (`/chunk/app…` and subdomain
  `chunk.<host>/app…`) 302 to it — rendered from the table's `app = true`
  by both consumers.
- `home.html` stays `= /` on the front door: the guest door. A
  logged-in visit quietly bounces to `/app` (whoami via
  `@stores/user`, the auth-home pattern); no cookie, no JS, no cap —
  the guest door renders, byte-stable.
- `/x/{id}` is the one link for any resource (`[front].x`): every id
  resolves here or is an honest 404, asked of each slepau's public
  face in turn — chunk's `/page/{id}` (`[front].x_local`), then kurji's
  `/kurji/{id}` — with the caller's own cookie, and the first face that
  answers is the page (`slepau/talebox/src/web/resolve.rs`). So a
  search hit or a `Resolve` link on a media id lands on the picture,
  not on chunk's 404; an id no slepau recognises gets one honest line.
- The one rule the shell can't enforce at runtime — a cross-island link
  is an `<a href>` through `app_href`, never `<Link>`/`navigate()` — is
  linted: `web/lint_islands.js` (in `build web`, so `agent web` and a
  release, and in `yarn test`) refuses a literal crossing before the
  build, and `routing`'s `Link` refuses a computed one at dev time.

## The gears — the mural becomes the mechanism

The gear metaphor is literally the answer to "intertwined": meshed
gears are apps working as one machine. So the gears stop being a
decorative diagram on one page and become **the app switcher,
everywhere**:

- **Live, from truth.** One gear per slepau *this box actually
  carries* (probed the way `hosts.js` builds `HOSTS`), meshed around
  the talebox ring. Spinning = up and connected; stopped =
  unreachable; absent = not in this build. The current hardcoded
  `inactive: true` on kurji is exactly the outdatedness this retires —
  state comes from probes and socket status, never from a constant.
- **"You are here."** Inside chunk, the masthead mark is *chunk's
  gear* meshing with a fragment of the talebox ring, in chunk's hue.
  Labels at readable size, thumb-tappable — gears are navigation now,
  so they meet navigation's bar.
- ~~**Tap the mark → the machine opens as an overlay: the
  switcher.**~~ Revised, and deleted. The overlay could not get you
  *home*: only the app gears are anchors, and talebox is the ring they
  mesh inside — so once you left the home island, nothing but the URL
  bar went back to it, and the launcher (safety, conflicts, the family
  line, the export) was unreachable. **The mark is a link to `/app`**
  instead. One tap reaches the launcher and a second reaches any
  island, which is one tap more than the overlay for a crossing and
  infinitely fewer for going home. It also leaves exactly one copy of
  the machine on screen at a time, in the two places it is the whole
  point of the screen (rule 3). Reopened, on a phone only, in
  `docs/ui/chrome.md`: the overlay becomes viable exactly when the
  *ring* becomes an anchor, which is the one thing that answers the
  objection above. Undecided — and the objection stands until it is.
- **Hero-sized on the front door.** The guest door keeps the full
  machine as its hero (for a guest, the page is the pitch); the
  member's home island shows the same component, alive. The gears
  *are* the launcher — no separate tile grid.
- **One component.** `web/common` owns it; layout for n gears meshed
  around a ring is computed (the math already lives in
  `utils_svg.js`), so the component scales when tavla, dacru, lanli
  and progra arrive — the current hand-placed three would not.
- **Entering an island is a dive into its gear** — the container
  transform, its traps and its sequencing live in
  `docs/ui/interiors.md`, "The gear dive".

## Color — one hue, small offsets

One **MAIN hue** for the whole box — a `--hue` token on `:root`, and a
family-configurable one at that: *your* talebox can be green-ish, the
cousin's amber-ish. Each island sets only `--hue-offset`; every color
token derives via OKLCH (`oklch` keeps perceived lightness constant
across hue rotation, so islands differ in *temperature*, never in
legibility). Independent islands, one sea.

This means rethinking the token layer over `water.css`, and that was
**played before it was tokenized**: the palette was chosen by eye in
the `/hue` playground and is now **locked in** — `hue: 150`, ground
chroma `0.024`, accent chroma `0.2`, islands fanned ±15 (auth +15,
chunk −15, kurji +30, vreji −30, samn +45, zarci −45; talebox, login
and emojis sit on the main hue). The tokens live in
`web/common/optics/styles/water.css` (`--hue` / `--hue-offset` / `--h`, every color
derived in OKLCH), which every page already bundles; each island sets
only `--hue-offset` in its own entry stylesheet. One island asks for one
more thing: kurji is a **darkroom** — `dark: true` in the registry puts
`.darkroom` on `<body>` (water.css), the dark theme with its grounds a
step lower (0.2) in *both* preferences, so the pictures are the only
bright thing in the room; the shell's cover pins it for a crossing out,
the same way it pins the tilt. The status tones
(`--tone-ok/warn/bad`) never rotate with the hue — green must always
mean safe — but share its lightness/chroma recipe;
`Status.svelte`, `SyncStatus.svelte` and the safety screen now read
them instead of mixing their own greens and reds. Auth's ad-hoc role
colors (`super`/`admin`/`user` in `Home.svelte`) still owe a fold into
the same vocabulary.

## Search — one overlay, scoped by island

chunk's Ctrl-F `Search.svelte` generalizes into the chrome: the same
overlay on every screen, **scoped to the island you're standing on**,
one gesture to widen to everything. Day one sources: chunk title
search (`actions.chunks.search` exists) and kurji filename search;
results grouped by app, every hit a `/x/{id}` universal link so results
keep working when a resource's owner is another node. lanli's semantic
layer now sits behind the same input (**built 2026-09-24**, below); the
input never changed.

**Built (2026-09-07).** `web/common/comps/Search.svelte`, mounted once
by the shell: Ctrl-F anywhere in it, or the field the launcher shows —
closed, it costs no pixels (a tool you open, never ambient chrome). It
opens scoped to the island you stand on (`Here`) when that island has a
source, to `Everything` otherwise, and one tap flips it. Sources are
declared in the manifest — `search: "Notes"` on chunk, `search:
"Media"` on kurji (`@stores/registry`, a label and nothing else) — and
loaded lazily by `@stores/islands`'s `search_sources()` through the
same `island.js` seam the root comes through (`export { search }`
beside `default`), so the guest door's bundle is untouched and asking
an island you haven't visited costs its bundle once. chunk's source
(`apps/chunk/search.js`) is the old `actions.chunks.search` — a quiet
POST, the server's regex over every note you can read — named by the
title field the row carries (`props.title`), else its id; kurji's
(`store.js`'s `search`) asks `/lanli/search` first and hands the ids it
names to its paged socket view in the same one-off ask, under a resource
tail the grid never subscribes to, and lets the socket go after. A
librarian that is absent, refusing or slow is no failure — the view is
asked with no ids, exactly as it was before there was one — and every row
is titled by the field that accounted for the query
(`apps/kurji/search_rows.js`): the filename when the name accounts, the
librarian's caption when that is what matched. Results group by
app, the island's own first, ↑/↓/Enter walk them, and every row is an
`<a href="/x/{id}">` — Enter clicks it, so a middle-click and the
shell's delegator see the same link. The rules — scope, grouping, the
cursor, which ask counts — are `@utils/search` under `search.test.js`,
which also holds the manifest and the seams together; kurji's side —
both legs and the title choice — is `apps/kurji/search_rows.js` under
`search_rows.test.js`. It is a takeover
(the machine berths; docs/ui/chrome.md). Back closes it the launcher's
way — push on open, `popstate` reads it (SHELL-6, 2026-09-21); Escape,
the × or a row close in place. (A media row's
universal link used to 404 on the box that owns it — the door rewrote
every local `/x/` to chunk's `/page/`; since 2026-09-07 it asks each
slepau's face in turn, see Routing above.)

## Resolve — content intertwines, not just navigation

`Resolve.svelte` in `web/common`: give it any `/x/{id}` and it asks the
view registry *who renders this kind of resource*, lazy-loads that
island's inline view, and renders it in place — media inside chunk
notes, chunks inside zarci, later everything inside tavla. Phased
honestly:

1. **Local resolution first** — same-box fetch, registry-rendered.
   Ships with the shell; needs no federation machinery.
2. **307-following — moot (C4, 2026-09-12, `c9129b9b`).** The
   page-level 307s are deleted: a foreign id resolves here or is an
   honest 404, and the only 307 left is a blob's holder.

Fallback is always a plain link: no view registered, bundle failed to
load, resource refused — degrade to `<a href="/x/{id}">`, never to a
broken hole.

**Built, phase 1 (2026-09-07).** Three pieces, and the words the link
had are every state that isn't the view:

- **The kind is the id's shape** (`@utils/resolve`, tested without a
  DOM): chunk mints `Proquint<u32>` — two quints — and kurji
  `Proquint<u64>` — four; a federated id carries its node's one quint
  before a dash (`north-babab_dabab`). Nothing else is asked, because
  nothing else is agreed on by every door — the front door has no shape
  rule at all and asks each slepau's face in turn instead (Routing
  above). The registry says who
  renders a kind — `inline: ["note"]` on chunk, `inline: ["media"]` on
  kurji — a label like `search`; the view is the seam's `Inline` export
  (`island.js`, beside `default` and `search`), so the guest door's
  bundle is untouched and the island's bundle is fetched once, whether
  a root or a card asked first. A kind no entry lists is a link.
- **`Resolve.svelte`** (`web/common/comps`) is the mount: the loader,
  then the view's own ask, under one bound (`RESOLVE_MS`, 8 s); the view
  says `ready` or `fallback`, silence is the link. It draws the `<a>`
  standalone and only the inside when mounted in one. Mounted in one is
  the first call site: `resolve_links`, a Svelte action beside
  `use:diagrams` on chunk's rendered `.page` — the editor's preview
  pane, the guest read page — that dresses each `/x/{id}` anchor
  *inside itself* (Svelte owns the `{@html}` nodes; swapping an anchor
  out from under it leaves a stray on the next render, the lesson
  `diagrams.js` already carries), also after every re-injection. The
  anchor stays the click, the middle-click and the words; an anchor
  wrapping a picture is the author's own view and is left alone, as is
  another origin's `/x/` (phase 2) and chunk's older `(chunk/id)`
  links, which still render as `/chunk/page/` links.
- **The two views.** chunk's `comps/InlineNote.svelte`: title and one
  breath of the note's words, plain text (the card *is* the link, so
  nothing inside it may be one — or a picture, or a card resolving in
  turn), over HTTP and not the socket — a refused note must be a link
  and nothing else, and the socket's `Err` paints the page's status —
  with one ask per note per minute shared by every card of it, since
  the live preview re-mounts the cards on every keystroke and chunk's
  door answers one request every two seconds. kurji's
  `InlineMedia.svelte`: the counter's own tile key
  (`type=image/webp&max=500_2`, pre-warmed for every kind kurji builds
  a poster for, so a tile never queues a build), the picture's `load`
  the ready and its `error` the fallback, the link's words as the
  caption unless they are just the id.

## The front door — the island where the machine shows whole

With the shell carrying the system onto every screen, the front door
itself gets small — which is the point:

- **Guest door** (`home.html`, static): gears hero, the pitch scroll
  (Truly yours / Local / Flexible / Crazy Fast / Philosophy),
  `run.html`, `what.html`, the `HomeLocal` fireworks. Unchanged for
  guests, invisible to members (rule 1: by the tenth visit, "Crazy
  Fast ⚡" answers nobody's question).
- **Home island** (`/app`, in the shell), top to bottom:
  - the machine, hero-sized and alive — the launcher;
  - **safety, one line when green**: `● Your data is safe — backed up
    2h ago`, expandable to the current `<dl>`. **Always one line**,
    amber and red included: a fresh box is amber for its whole first
    day (nothing sealed, first scrub 24h out), so pre-expanding on
    amber means expanded on every visit — which teaches the eye to
    skip the strip. vreji's headline *is* the reason (`A file is down
    to its last copy.`); the detail is one tap. Post-D5 the line carries its honesty
    timestamp when stale — *"as of 6pm"*, a replica that can't reach
    home says when it last knew, never shrugs. A refactor of
    `Safety.svelte`, not a rewrite: same fetch, same gating, a
    `<details>` around the table. The gate is the `status:read`
    *capability*, not a role — a household that wants every member to
    see the safety line grants members the cap, no code owed;
  - **conflicts badge**: `2 copies waiting for you` → chunk's inbox.
    The count is chunk's to answer — `GET /chunk/conflicts`, the
    caller's own live copies, zero once resolved. (A first cut read it
    off the `/vreji/safety` payload to save an endpoint, which was
    wrong three ways at once: an append-only log never counts down, it
    counted the whole node's copies at an admin who couldn't resolve
    them, and the `status:read` gate hid the number from the very
    member whose inbox it was. The constraint being protected — no
    `/chunk/stream` socket held open by home — never required avoiding
    chunk's *HTTP* door.) Zero renders nothing.
    **It is a strip on this island, not a badge in the chrome.** A
    chrome badge would have to be live, and live means the chrome
    holding `/chunk/stream` open on every page of the shell — which
    undoes the whole point of a socket that is open exactly while
    something watches it (step 4). One quiet request on the island
    says the same thing and costs nothing to leave;
  - **family line** (member-tier): the people themselves — their faces
    and their names — and the boxes as the federation map's marks, for
    everyone. Belonging to the family means getting to know its shape,
    and the doc is public at `/fed/doc` anyway. The sentence it used to
    print (`4 people · 3 nodes`) stays as the row's label, so a screen
    reader still hears it. The admin's line additionally
    carries `1 waiting` and is a door into auth's panel, where every
    ceremony already has its screen (`fed`, `fed/invites`, `fed/flip`,
    `fed/pins`, `sites/…`); a member's line is inert — the queue is a
    count you can't act on, i.e. a nag, so the server answers them 0.
    The pending-node badge is the one thing that must not be missable
    — a joining node is a human staring at `Waiting for approval…`;
  - ~~**Download my data**~~ — **moved** to the account page
    (`Account.svelte`, "Your data"; docs/ui/chrome.md "Relocations").
    The exit hatch is still a right (`docs/talebox_recovery.md`);
    "one tap from home" was that right's expression, not the right
    itself, and the room it belongs to is the one that already holds
    the rest of what is yours.

## The revamp, per app

What each island sheds (its private copies of system concerns), and
what it keeps or gains. The destroy contract applies to every row.

| App | Sheds | Keeps / gains |
|---|---|---|
| **chunk** | its second login page (`pages/Login.svelte` — deleted; bounce to `/login?path=…`); its drawer wrapper; private Ctrl-F (donates it to the chrome); the `Apps.svelte` name (→ `Views.svelte` — it switches chunk's views, not apps) | all its views; `Conflicts.svelte` stays **the** inbox, badged by the chrome; first island through the door — it proves the contract |
| **kurji** | `Drawer.svelte`/`User.svelte` near-copies | its grid; the quota card moves into the chrome's identity popover; proves two refcounted sockets on one page |
| **auth** | ad-hoc role colors (→ hue vocabulary); the ceremonies' long theory (→ `/app/fed/how`) | its state-aware home stays the guest-door pattern; the panel is the people/nodes island; the chrome badges its approvals; gains the one federation map — `docs/ui/federation.md` |
| **vreji** | — | island; stays the truth the safety line reads |
| **samn**, **zarci** | ad-hoc headers | **not islands** (revised): they are `optional` and not routed on the front door, so the shell's origin can't reach their apis — they keep their standalone doors; zarci's `Icon.svelte` (named inline SVGs) promotes to `@comps/Icon.svelte`, filled as files are touched — no big-bang migration |
| **login** | — | **not an island**: it's the threshold, crossed before the shell exists. Standalone, and **achromatic** — `--c-bg`/`--c-acc` zeroed in its entry stylesheet. It is the one page every slepau lands you on, so it tilts toward none of them; color returns the moment you're through |
| **emojis** | — | its picker already lives at `@comps/Emojis.svelte`; the page stays a utility |
| **talebox** | marketing-first layout for members | guest door + shell entry + home island |

**login's open questions** — answered 2026-09-07 (`docs/ui/auth.md`,
"login's dead end is closed"): `Login.svelte` is three states and no
Router (sign in, forgot, an invite link's own room), and the
forgot-password flow is **Forgot?** beside the password field, which
opens `/login/reset` — ask an admin for a reset link, it lands here —
with the old change form folded in beneath; the Reset tab is gone.

Cross-cutting chores, folded in as files are touched — all three done
by 2026-09-07: the `login?path=` URL is built by one helper
(`login_href()`/`login()` in `@utils/utils`; samn's door, auth's
`Home.svelte` and the `Gate` every island stands behind use it); the
profile photo lives in auth's `Account.svelte`, not chunk's; and the
drawer's user card lives once, in `web/common/comps/Drawer.svelte`
ahead of the slot — chunk's and kurji's drawers are only their own
views.

**The hole in the map** — closed: lasna's phantom `pages` were pulled
from `config/routes.toml`; when lasna grows a web app it gets routed
then.

## What this spends — said out loud

- **The destroy contract is a retrofit.** Every app today leaks
  listeners and owns its sockets for life. Budget real per-app work;
  chunk first because it's the richest and proves the pattern.
- **`SocketDB` grows a lifecycle** (refcount, release, keep-alive
  grace). `web/common/stores/socket.ts` is load-bearing for every app
  and the bridge — this is the change to review hardest.
- **The webview matrix tax applies.** The shell must be verified under
  `app stack --bundled`, per `app/readme.md` — anything touching
  routing, storage or asset resolution behaves differently on Tauri's
  asset protocol.
- **One `routes.toml` change** (path shape → shell html) — cheap, but
  it must pass `nginx check` on every flavor and the binary's door
  together.
- **The hue rework touches every stylesheet eventually.** The
  playground step exists precisely so the expensive part happens once,
  after the palette is chosen by eye, not twice.

## What this refuses

- **A hard mono-SPA** — one eager bundle, one Svelte tree. Roots and
  lazy islands or nothing; the blast-radius and payload cons are only
  solved by that structure.
- ~~**Killing the standalone doors.**~~ Revised — killed on purpose.
  The fear was "an island reachable only through the shell is an island
  the shell can sink"; what actually sank things was every app living in
  two mount contexts (routing drift, the Tauri table fork, and the
  bundler assert that blocked lazy islands all traced back to it). The
  islands' `/app` route serves one static html; if the shell regresses,
  everything regresses together and loudly — which is the failure mode
  we can actually notice and fix.
- **Gears as decoration.** If a gear can't be tapped, labeled and
  state-truthful, it doesn't ship in the chrome.
- **A guest-visible "log in to see more".** Rule 2.
- **A cross-app inbox framework.** The safety line + conflicts badge
  answer "is anything waiting on me?"; an aggregation layer does not
  pay for itself at family scale.
- **Tokenizing the palette before the playground.** Choosing OKLCH
  offsets in a code review instead of by eye is how a rethink becomes
  a repaint.

## Sequencing — each step pays alone

1. **Hue playground.** The utility page with live sliders, on real
   components. **Built and harvested**: `web/apps/play`'s `Hue.svelte`,
   served at `/play/hue` (the `/play` sandbox is a `[front].pages` route
   beside `/emojis`; it also holds the gears, atoms and fed scenes). The chosen
   palette is locked into `web/common/optics/styles/water.css` (see "Color" above);
   the playground stays for the next repaint — `web/apps/play/hue.js` holds
   the one recipe table, its defaults are the locked values, its `Copy CSS`
   emits the shipped shape, and `hue.test.js` holds the two files token for
   token in both themes.
2. **Shell skeleton + registry + home island.** Chrome masthead
   (mark, identity, honesty slot), router, whoami bounce from
   `home.html`. Mounts only the home island; the guest door must not
   change by a byte.
3. **The gear component, rebuilt.** Computed n-gear layout, live
   states; lands in the chrome and swaps into the guest hero. The old
   hand-placed three retire. (The overlay switcher this step shipped is
   gone — see "The gears" above: the chrome's mark goes home, and the
   home island is the launcher.)
4. **chunk becomes the first island.** Destroy contract, socket
   refcounting in `SocketDB`, login page deleted, `Apps.svelte`
   renamed, drawer folded into the chrome. This step proves the
   architecture; nothing else adopts until it's green.
5. **kurji follows.** Two sockets refcounted on one page, quota into
   the identity popover.
6. **Home island grows its strips.** Safety folds to one line,
   conflicts badge, family line, export link — mostly rearranging
   already-built work.
7. **Search overlay** generalized from chunk's, scoped-then-widen.
   **Built** — see "Search" above; chunk's private `Search.svelte` is
   gone, its source module stays, and `docs/ui/chrome.md` records where
   the one control went.
8. **`Resolve.svelte`, local-first.** Registry-rendered inline views;
   its 307 phase is moot — C4 (2026-09-12, `c9129b9b`) deleted the
   page-level 307s. **Built, phase 1** (2026-09-07): notes and media,
   inside chunk's notes — see "Resolve" above.
9. **vreji, samn, zarci adopt**; dedup chores land as their files are
   touched. **Done.** Two things it settled that the earlier steps had
   left open:

   - **An island gates itself.** Behind its own door an app asks who
     you are in `index.js`, against the loading screen in its html, and
     mounts nothing until the answer is yes. The shell has no such
     moment — the registry mounts the root — so vreji and samn, which
     only a super admin may open, carry `@comps/Gate.svelte`. Through
     their own doors it costs a frame of nothing: `user_promise` is one
     shared promise and is already settled by then.
   - **The registry went lazy for real** (revised — the eager registry
     was a 700 KB bundle and a documented bundler assert). Every island
     is a true `() => import(...)` now: the shell's sync JS is ~33 KB
     and each island's ~30–220 KB loads on first visit. Two things made
     it possible: killing the standalone member doors (an island root
     that is also another target's entry was half the trigger), and the
     manifest/loader split — `registry.js` (shared, loader-free, safe
     for the guest door's Gears) vs `islands.js` (shell-only, the
     `import()`s, each through the app's one-line `island.js` seam —
     see its comment for the bundler reason).

   No gears point at samn or zarci: `HOSTS` has no entry for them, and
   that stays true — a box shouldn't advertise a door it may not be
   carrying.

Validation per step: `agent web`; the guest door diffed logged-out
(byte-stable); `nginx check` when `routes.toml` moves; `app stack
--bundled` for anything the shell touches. When touching the registry
or islands, cold-build (`rm -rf .parcel-cache`) before trusting it: a
warm parcel re-run after a bundler crash reports success from cache.
