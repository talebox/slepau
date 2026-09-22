# The shell, audited — the frame, the door, and the move between islands

> **Status: report** (dated audit, 2026-09-21). A reading audit of the frame
> every app wears: `web/apps/talebox/` (the shell island), `web/apps/login/`,
> the door gates in `web/apps/auth/`, the machine
> (`web/common/comps/Machine.svelte`), the crossing machinery
> (`web/common/stores/cover.js`, `web/apps/talebox/shell.js`) and the
> promises' user-visible faces. **No code was changed**; the diff is this doc
> and one row in `docs/readme.md`. Findings are `SHELL-n`, ranked in §2; §3 is
> the drill-down a fix child can be cut from. Read beside `docs/ui/chrome.md`
> (the design of record), `docs/ui/plan.md`, `docs/ui/auth.md` and
> `docs/talebox_plan.md` §The promises.

## 1. The answer in five lines

The plumbing is sound: one URL scheme (`/app/<name>/…`), one island mounted at a time, a cover over the expensive swap, Back that swaps correctly, and gates that refuse in words (`@comps/Gate.svelte:55-84`).
What is broken is that the system has no handles: at rest the whole ambient chrome is a ~9px serration and a ≤40px-wide crescent of a gear whose centre is ~26px off-screen (`utils/chrome.js:101`, `Machine.svelte:1799-1804`), and the only way to switch apps, reach home, or find the launcher is an *invisible* 44×128px hitbox in the top-left corner (`Machine.svelte:1880-1888`, `:2144-2145`).
Every system job that was once visible somewhere — who you are, settings, sign-out — now lives only on home, and one of them is commented out (`Identity.svelte:180-200`) against `chrome.md:446-451`, which says it lives in the card.
So the loop a person lives in costs a launcher they must already know about, ~1.1s of grey per hop (Back included: `cover.js:63-64` + `calm.js:33-45`), and five steps to leave.
Nothing is broken in the plumbing; the *surface* stopped saying where you are or how to get out, and that is what "feels broken" is.

## 2. Ranked defects, and the promises against the surface

### The promises (`docs/promises.toml`) and their faces

| promise | the face | verdict |
|---|---|---|
| 2, 6 — conflicts return as named copies an inbox empties | home strip `N copies waiting for you` → chunk's inbox (`Home.svelte:248-256`) | **shows** |
| 9 — leaving is trivial | `Download my data` → Account, "Your data" (`Account.svelte`, `chrome.md:825-833`) | **shows**, one island deep, on purpose |
| 11 — one install, one login, one URL scheme | one login (`Gate` → `login_href()`, `utils.js:208-215`); `/x/{id}` resolves at any node | **partly contradicted**: from inside the shell a `/x/` link is a *page load out of the shell*, and a media one lands on raw bytes (`search.js:22,75`, `shell.js:191`, `web/resolve.rs:44-60`) — §3 SHELL-4 |
| 12 — offline never lies; pending wears the grey check; staleness is badged | the guest door only (`SyncStatus.svelte:6-12`, "Not in the shell") | **hidden** in the shell: the machine's hue and motion are the only statement, and they carry no words or counts |
| 15 — safety is one screen | home's one-line strip (`Safety.svelte:44-76`), hue on the frame | **shows** (detail is vreji's, super-only) |
| 16 — notifications are few and chosen | the bottom-left cards (`Notifications.svelte`) | shows the budget, but they are **silent to assistive tech** — no `role="status"`/live region (§2 SHELL-10) |
| 17 — revocation is honest | `Signed out — log in again` (`Shell.svelte:412-419`) | shows |
| 1, 3, 4, 5, 7, 8, 10, 13, 14, 18 | no daily face on this surface | not a shell question (10's face — the update strip — is `Home.svelte:222-236`) |

### Ranked defects

| id | in the owner's terms | evidence | "fixed" means | smallest version | size |
|---|---|---|---|---|---|
| **SHELL-1** | "There's no button anywhere. I can't get home, or to another app, unless I already know the corner is one — and the frame never says what app I'm in." | `Machine.svelte:1880-1888` (invisible `button.corner`), `:2144-2145` (`max(44px, …)`, `background:none`), `utils/chrome.js:38-48` (`sliver: 40`, `depth: 30`), `x_rest` (`chrome.js:101`) = 40−66 = **−26px**, label on the cap (`Machine.svelte:1799-1804`); `chrome.md:251-253` admits it ("a sliver, not a button … open, but shipped this way first") | one always-visible, labelled control whose accessible name says "open the launcher", ≥44px, in a place islands are told to keep clear | draw the traveler's word on the *visible* sliver at rest (the berth's word machinery, `Machine.svelte:912-1027`, already bends a word onto a border) and keep the corner hitbox under it | wave (design) |
| **SHELL-2** | "How do I sign out? I have to go home, open my name, open a gear, scroll to the bottom." | sign-out is commented out at `Identity.svelte:180-200`; the only remaining sign-out is `Account.svelte:399`; the card mounts *only* on home (`Home.svelte:211`), and in-shell drawers deliberately skip it (`Drawer.svelte:36-42`); `variant="chrome"` (the masthead popover) has no call site at all; `chrome.md:446-451` and `Home.svelte:206-209` both claim sign-out is in the card; `chrome.md:533-535` promised the launcher would inherit identity, and it has only the search field (`Search.svelte:156-172`) | the way out is reachable from any island in ≤2 taps, and the docs stop lying | mount `Identity variant="panel"` inside the launcher, beside the search field; uncomment the sign-out (or delete it and say so) | one-liner + one-liner |
| **SHELL-3** | "Every hop feels slow — even back to a page I was just on." | `cross()` raises the cover for *every* swap (`shell.js:76-107`); cover = 180ms up (`cover.js:63`) + `CALM.n = 36` good frames ≥600ms at 60Hz (`calm.js:33-45`) + 280ms down (`cover.js:64`) ⇒ **≥1.06s**, ≥1.66s at 30Hz, plus the island's mount; `popstate` takes the same road (`shell.js:123`) | revisits and Back are instant (nothing is being hidden — the module is already imported and the old tree is one `$destroy`); first visits keep the cover | `raise()` answers `false` when the target island's module is already loaded (`@stores/islands` is where that is known) | one-liner + refcount |
| **SHELL-4** | "I searched from the shell and it threw me out of the shell." | every row is `/x/{id}` (`search.js:22,75`), which the shell does not own (`shell.js:191`), so the browser does a full load; `/x/` resolves to chunk's *guest* page or kurji's raw bytes (`web.rs` `Route::Resolve`, `web/resolve.rs:44-60`); a media hit therefore leaves the shell and shows a bare image | a hit opens the owner island *in* the shell, at the resource | notes: point chunk's source row at the island's own route; media: a wave — kurji opens tiles, not URLs, so the island needs an "open this id" route | one-liner (notes) / wave (media) |
| **SHELL-5** | "The address bar says something the screen doesn't." | `match_route` hands any unowned `/app/…` to home (`registry.js:205-213`), and each island's `Router` falls back to its default route (auth → Desk, kurji → Room): `/app/kurjii` → home, `/app/kurji/nonsense` → the Library, `/app/auth/fed/root` → the Desk | an address the shell cannot honour says so, in one line, rather than showing a different room | shell-side: when no entry owns the path, mount a "nothing here" island instead of home (one branch in `show()`); per-island unknown subpaths need each `Router`'s default handled | one-liner + per-island |
| **SHELL-6** | "Back doesn't close search — it changes the app behind it." | `Search.svelte` has no history contract (Escape at `:143-152`, × at `:210`, a row at `:230`); the seam swaps on *any* URL move (`shell.js:123`), so Back raises the cover, crosses islands, and the search stays up over the new one | Back closes a takeover, like the launcher's (`Shell.svelte:207-219` is the model) | push a state on open + `popstate` → close (the launcher's contract, copied) | one-liner |
| **SHELL-7** | "Screen reader / keyboard: the launcher is announced as an empty dialog, and Tab walks out of it into the page behind." | the `role="dialog" aria-modal` sits on the *backdrop* (`Shell.svelte:334-340`) while the gears are siblings in `Machine.svelte`; nothing sets `inert`/`aria-hidden` on `#island` anywhere (no `inert` in `web/`); `Search.svelte:175` has the same shape, though its contents are inside | a modal that contains its own content and takes the page behind out of the tree (or `inert`) | put the dialog role on a wrapper that contains veil + machine, and toggle `inert` on `#island` from the overlay/takeover state | one-liner + one attribute |
| **SHELL-8** | "The login page won't let me zoom, and the fields have no labels." | `login/index.html:10-11` (`user-scalable=no;user-scalable=0`), `Login.svelte:86-92` and `Invite.svelte:74-96` (placeholders only, no `autocomplete`) | pinch-zoom works; every field has a name a screen reader reads | delete the two `user-scalable` tokens; add `aria-label`/`<label>` and `autocomplete="username"/"current-password"/"new-password"` | one-liner |
| **SHELL-9** | "A cold deep link shows an empty coloured screen until the app arrives." | `shell.html:26` mounts an empty `#island`; the shell's boot `show()` raises no cover (`shell.js:131`), and islands carry no loading screen (those are the standalone doors' html, `docs/ui/plan.md` step 9) | the first paint is the machine *and* a quiet line where the island will be | one static sentence inside `#island` in `shell.html`, replaced by the mount | one-liner |
| **SHELL-10** | "Nothing announces the error card." | `Notifications.svelte:6-10` — no `role="status"`/`aria-live`; it is the only error channel for login/password change (`Login.svelte:39,45`) and uploads | a card is announced politely as it appears | one attribute on the container | one-liner |
| **SHELL-11** | "Coming back to an app always drops me at its front door — the note or photo I was reading is gone." | gear hrefs are always `app_href(name, "/app")` (`registry.js:180-201`), and every crossing destroys and re-mounts the island (`shell.js:45-54`) | the launcher remembers where you were in each island (or the doc says out loud that it doesn't) | a per-island "last path" map consulted by `carried()`'s href | wave (taste) |
| **SHELL-12** | Doc/code drift found while auditing | `chrome.md:1035` says "pitch 20" while `utils/chrome.js:41` says `pitch: 15` (and `chrome.md:217` says 15); `Machine.svelte:178` declares `side` defaulting `"right"`, `Shell.svelte:186-190` defaults `"left"` | one number, one default, in both places | fix the prose | one-liner |

## 3. Drill-down: the top five

### SHELL-1 — the machine has no visible door

**The path.** `Machine.svelte` renders `button.corner` only in the `parked`
and `closing` poses (`:1882-1888`); its box is `max(44px, --gear-notch-w)` ×
`max(44px, --gear-notch-h)` (`:2144-2145`) with `background: none; border: 0`
(`:2146-2151`) — invisible, but live over the island's top-left 44×128px.
The visible thing beside it is the traveler `<a class="lead">` (`:1778-1804`):
a gear parked at `x_rest = mu(sliver) − tip` (`utils/chrome.js:101`), which at
the settled pitch 15 and 26 teeth is 40px − 66px = **−26px**, with its word
drawn *at that centre* (`:1799-1804`) — so the resting chrome carries no
readable name; the word appears only on a visit (centre at +30px, `x_visit`,
`chrome.js:103`) and rides away again after `linger: 0.5`. `on_lead`
(`:1355-1359`) does nothing in the parked pose, so the crescent the eye does
see is a link to the island you are already on. The doc's own cost line is
`chrome.md:251-253`.

**Edge cases a fix must not break.** The visit's label must stay the same
stationary-cap word (the cheat family, `chrome.md:352-364`); the parked pose
must stay a hairline (`chrome.md:984-986` refuses permanent furniture for
known facts — so a visible handle has to be part of the frame, not a pill
beside it); the corner stays the launcher's target, or the pointer contract
in `shell.scss` (`#chrome { pointer-events: none }`, `:is(a, button) { auto }`)
changes for every island; the notch variables must keep reporting the real
intrusion (`Machine.svelte:1652-1658`) or islands pad against nothing; the
reduced-motion frame must stay readable as a standstill (`chrome.md:471-476`).

**Tests that would pin it.** `utils/chrome.test.js` already drives the
schedule frame by frame — add a case asserting the resting pose's visible
extent (`x_rest` + tip) is at least what the notch reports; a source-level
lint in the `lint_islands.test.js` style (web's `test` is `node --test` over
pure modules — there is no DOM lane, `docs/app_testing.md` lane 3 is still a
plan) asserting the parked pose renders a control with a non-empty accessible name.

**Files a fix child would touch.** `web/common/comps/Machine.svelte` (the
parked word, the corner), `web/common/utils/chrome.js` (`KNOBS`), maybe
`web/common/comps/Gears.svelte` if the berth's word helper moves, plus
`docs/ui/chrome.md`.

### SHELL-2 — identity and the way out are unreachable from an island

**The path.** `Home.svelte:211` is the only mount of `Identity` in the shell
(`variant="panel"`). Its card's sign-out is commented out
(`Identity.svelte:180-200`; deliberate — commit `1da19815` moved it to
Account), so the head row's only live act is the Settings gear
(`Identity.svelte:165-178`) → `/app/auth/account` (`app_href`, `:34`), whose
sign-out is `Account.svelte:399`. In an island the shared card is skipped on
purpose — `Drawer.svelte:36-42` mounts it only when `!IN_SHELL` — so from
`/app/kurji`, leaving is: corner hitbox → launcher → ring (home) → scroll →
identity strip → gear → Account → scroll → Sign out.

**Edge cases a fix must not break.** One answer to "how do I get out"
(`chrome.md:446-451`) — do not create a second; `logout()` does
`location.href = "/"` (`utils.js:195-197`), so a sign-out inside the shell
lands on the guest door (fine) and must stay a `<button>`, not an `<a>` the
delegator would intercept; the card must not open a socket or it breaks
auth's and home's destroy contract; a card in the launcher must be legible
over the blurred veil without becoming the thing that eats the frame's tap
(`on_frame`, `Machine.svelte:1377-1394`); once it renders there, `Identity`'s
dead `chrome` variant (`:15-16`) should be deleted rather than left looking
supported.

**Tests that would pin it.** A pure table test (the `@stores/registry` / `registry.test.js` style) for "which surfaces can reach identity", a source lint that every shipped surface offers one sign-out, and a `covers` row in `docs/promises.toml` tying promise 11's "one login" to "one way out".

**Files a fix child would touch.** `web/common/comps/Identity.svelte`,
`web/apps/talebox/Shell.svelte` (or `Machine.svelte`'s open pose),
`web/common/comps/Drawer.svelte`, `docs/ui/chrome.md` §Relocations.

### SHELL-3 — every crossing costs a second, Back included

**The path.** Every way into another island but the dive ends in `cross()`
(`shell.js:76-107`): `raise(next)` → the slab fades up (`cover.js:120-133`,
`UP = 180`) → `raised()` resolves at the fade's `introend`
(`Shell.svelte:383-402`) → `move()` + `show()` → `drop()` (`cover.js:149-163`)
waits `calm` — 36 consecutive frames ≤35ms, i.e. ≥600ms at 60Hz, 1.2s at
30Hz, capped at 5s — then clears the store, which starts the 280ms fade out
(`DOWN`). The seam fires on `pushState`/`replaceState`/`popstate` alike
(`seam.js:44-54`), so Back and a revisit pay exactly what a first visit pays,
even though the island module is in memory and the mount is a synchronous
`new App(...)` (`islands.js:123-137`).

**Edge cases a fix must not break.** The cover exists because a swap lays out
and paints a whole new tree — a *first* visit must keep it (`calm.js`'s header
carries the measurement); the slab is also the only place the palette
crossfades (the ground `cut`s in one frame beneath it, `cover.js:57-62`), so
skipping it for revisits must still pin `leaving$`/`leaving_dark$`; a skip must
not race a cover already up (`raise`'s `phase === "hold"` branch,
`cover.js:127-128`); the dive must stay uncovered (it brings its own disc,
`shell.js:135-147`).

**Tests that would pin it.** `@stores/cover` is pure enough to drive with a
fake rAF (the `calm.test.js` precedent): "a `raise()` to an already-loaded entry resolves at once with `false`"; "two `raise()`s in a row are one cover". A felt-cost ceiling belongs there, not in a pixel lane.

**Files a fix child would touch.** `web/common/stores/cover.js`,
`web/common/stores/islands.js` (a loaded-set the shell can ask),
`web/apps/talebox/shell.js` (`cross`, the delegator),
`web/common/utils/calm.js` if the hold shortens, `docs/ui/chrome.md`.

### SHELL-4 — the chrome's search leaves the shell

**The path.** `@utils/search` mints every row's href as `x_href(id)`
(`search.js:22`, `:69-76`); `Search.svelte:228` renders it as a plain `<a>`;
the delegator refuses anything outside the registry (`shell.js:186-192`,
`ours` at `:108`), so the browser navigates for real to `/x/{id}`. The front
door resolves it by asking each local kind's public face in turn (`web.rs`
`Route::Resolve` → `web/resolve.rs:33-60`): chunk's `/page/{id}` — the
*guest* read page — then kurji's `/kurji/{id}`, which is the rendition bytes
themselves ("the bytes are the page", `resolve.rs:52-58`). A `Ctrl-F` hit in
kurji lands on an image in a tab with no chrome, no machine and no way back
but the browser's Back (itself a full load).

**Edge cases a fix must not break.** The universal link must keep working for
a resource this box does not own (promise 11; `resolve.rs`'s "couldn't ask is
never nobody" rule); middle-click/new-tab must keep landing somewhere honest;
`Resolve.svelte`'s fallback is the same `/x/` anchor and inherits whatever the
fix is; the inline cases (`InlineNote`, `InlineMedia`) already work, so the
fix is about the top-level row only.

**Tests that would pin it.** `@utils/search` is already under
`search.test.js` — add a case asserting a row's href sits inside the shell's
owned set for every source this box carries, with the universal link kept as the fallback; the door side is already pinned by
`slepau/talebox/src/web/tests.rs:a_universal_link_to_a_media_id_lands_on_kurjis_face`
(promise 11's cover), which the fix must keep green.

**Files a fix child would touch.** `web/common/utils/search.js`,
`web/apps/chunk/search.js`, `web/apps/kurji/store.js` (`search`, adding the
island's own href), `web/apps/kurji/Index.svelte` + `Room.svelte` if a per-id
route is added, `web/common/comps/Search.svelte`.

### SHELL-5 — an /app URL the shell cannot honour shows a different room

**The path.** `match_route` (`registry.js:205-213`) falls back to `HOME` for
any path under `/app` no entry owns — and the home entry's prefix is `/app`,
which owns everything under it, so `/app/kurjii` is home, silently. Inside an
island, `pick` returns a `Router`'s default route when nothing matches
(`routing/Router.svelte:82-88`, `Route.svelte:20-24`), and every island
declares one: auth's `Index.svelte:38-40` (AdminPanel → Desk) and kurji's
`Index.svelte:249-251` (Room). So `/app/auth/fed/root` — a URL `auth.md`
names for the root ceremony — renders the front desk, and
`/app/kurji/nonsense` renders the Library.

**Edge cases a fix must not break.** The fallback is deliberate — "an
unmapped path under /app lands there rather than blanking the shell"
(`registry.js:204-206`) — so a fix must not blank; the islands' default
routes are their own home (chunk redirects `/` to `/well/`,
`Views.svelte:33-37`), so a per-island fix cannot simply delete them; `/app`
itself must keep mounting home; a notice must not fire for a slepau this box
does not carry (`HOSTS` is the authority, `@utils/hosts`).

**Tests that would pin it.** `registry.test.js` is `match_route`'s home — add "an unknown app segment under /app is not home"; a per-island test can assert an unmatched path renders the notice; `slepau/talebox/src/web/tests_dialed.rs` is where a dialed URL that stops being routable is caught.

**Files a fix child would touch.** `web/common/stores/registry.js`,
`web/apps/talebox/shell.js` (`show`/`mount_island`), one notice component in
`web/common/comps/`, and per-island `Index.svelte` if the default routes go.

## 4. What I deliberately did not cover

- **Anything inside an island another child owns right now**: kurji's chrome
  and library views, chunk's views, the library's filing line. I read kurji's
  `Tabs.svelte`/`Index.svelte`/`Drawer.svelte` only to know what the shell must
  hand them; nothing there is audited here.
- **The machine's animation correctness** — the solver, the mesh, the tick
  schedule. `gears.test.js`/`chrome.test.js` already prove those; I ran no
  builds or tests beyond the gates.
- **Pixels.** Everything here is read from source. Whether the resting
  crescent's clipped tail actually shows a glyph, whether the launcher's
  `backdrop-filter` survives Tauri's asset protocol, and the felt cost of a
  crossing on a real phone are browser facts (`chrome.md`'s owed `app stack
  --bundled` run; `docs/app_testing.md` lane 3 is still a plan).
- **The Tauri bridge and the installed-app door** (`app/`), the notification
  transport's Android/iOS half, dacru (no web surface), the guest door's content.
- **The other promises' machinery** (1, 3–5, 7, 8, 10, 13, 14, 18) — they have
  no face on this surface; `promises.rs` keeps them.
- **The atlas** (`docs/ui/atlas.md`): generated, and read only as a route list,
  never as evidence. `atlas check` could not run in this worktree — it needs
  `web/node_modules`, which a fresh worktree does not carry and installs were
  out of scope — and no `web/` file changed here, so it cannot have drifted
  from this audit.

## 5. The first fix

**SHELL-2's smallest version: put identity — and the sign-out — back where the
docs already say it is, and mount it in the launcher.** Reasons: (a) it is the
cheapest true thing on the list — one commented-out button plus one
`<Identity variant="panel" />` beside the launcher's search field, and
`chrome.md:533-535` already assigns identity to the overlay; (b) it restores a
*right*, not a taste — the way out is currently five steps deep and exists
only on home, and nothing in the architecture requires that; (c) it is
independent of SHELL-1's design decision (whether the parked machine grows a
visible handle) and it makes the launcher worth discovering, which is SHELL-1's
precondition; (d) it is testable without a pixel lane (a source lint plus an
`@utils` table), which is what web's test story can actually keep. SHELL-1 is
the first *wave* after it, and SHELL-3 belongs in the same wave — a shell that
says where you are and lets you leave, but takes a second to do either, still
feels broken.
