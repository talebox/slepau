# UI atlas

What each screen shows, extracted from a dedicated Parcel build —
regenerate with `atlas render` (web/atlas/). Do not edit by hand.

- routes are `BASE`-relative; an island's BASE is its `/app/...` prefix
  in the shell — the only member door; the old `/<app>/app` member URLs
  redirect there (`@utils/base`).
- `{expr}` marks a dynamic part of a resource, endpoint or link.
- facts sit on the file that holds them; a screen lists only what is
  reachable from it alone, the rest is under "always on" or "shared".

## auth

### Index.svelte — island `/app/auth`
(BASE = `/app/auth` — the shell is the only member door; the old `/auth/app` shape redirects here)

Routes:
- `BASE/account` → Account
- `BASE` → AdminPanel
  - `BASE` → Desk
  - `BASE/sites` → Sites
  - `BASE/admins` → Admins
  - `BASE/sites/:site_id/users` → Users
  - `BASE/sites/:site_id/invites` → Invites
  - `BASE/fed` → Federation
  - `BASE/fed/how` → How
  - `BASE/fed/invites` → NodeInvites
  - `BASE/fed/flip` → Flip
  - `BASE/fed/pins` → Pins
  - `BASE/fed/root` → RootKey

**Account** — `BASE/account`
- Account.svelte — gate: logged_in · http: `POST /media/media`, `PATCH /auth/user`

**AdminPanel** — `BASE`
- AdminPanel.svelte — gate: admin

**Desk** — `BASE`
- Desk.svelte — links: `BASE/fed/invites`, `BASE/sites`, `BASE/fed`, `BASE/admins`, `BASE/sites/{invite.site}/invites`

**Sites** — `BASE/sites`
- Sites.svelte — links: `BASE/sites/{site.id}/users`, `BASE/sites/{site.id}/invites`

**Admins** — `BASE/admins`
- Admins.svelte — gate: super

**Users** — `BASE/sites/:site_id/users`
- Users.svelte — links: `BASE/sites/{site_id}/invites`

**Invites** — `BASE/sites/:site_id/invites`
- Invites.svelte — links: `BASE/sites/{site_id}/users`

**Federation** — `BASE/fed`
- Federation.svelte — links: `BASE/fed/how`, `BASE/fed/{path}`

**How** — `BASE/fed/how`
- How.svelte — links: `BASE/fed/invites`, `BASE/fed/root`, `BASE/fed/flip`, `BASE/fed/pins`, `BASE/fed`

**NodeInvites** — `BASE/fed/invites`
- NodeInvites.svelte — links: `BASE/fed/how`, `BASE/fed/root`, `BASE/fed`

**Flip** — `BASE/fed/flip`
- Flip.svelte — links: `BASE/fed/how`, `BASE/fed/invites`, `BASE/fed`

**Pins** — `BASE/fed/pins`
- Pins.svelte — links: `BASE/fed/how`, `BASE/fed/invites`, `BASE/fed`

**RootKey** — `BASE/fed/root`
- RootKey.svelte — links: `BASE/fed/how`, `BASE/fed/invites`, `BASE/fed`

Shared by several screens:
- store.js — http: `GET /auth/desk`, `GET /auth/sites`, `POST /auth/sites`, `PUT /auth/sites/{site_id}`, `DELETE /auth/sites/{site_id}`, `GET /auth/sites/{site_id}/users`, `POST /auth/sites/{site_id}/users/{user_id}/revoke`, `POST /auth/sites/{site_id}/users`, `PATCH /auth/sites/{site_id}/users/{user_id}`, `DELETE /auth/sites/{site_id}/users/{user_id}`, `GET /auth/sites/{site_id}/invites`, `POST /auth/sites/{site_id}/invites`, `DELETE /auth/sites/{site_id}/invites/{id}`, `POST /auth/sites/{site_id}/services`, `GET /auth/admins`, `POST /auth/admins/{user_id}/revoke`, `POST /auth/admins`, `PUT /auth/admins/{user_id}`, `DELETE /auth/admins/{user_id}`, `GET /auth/fed`, `GET /auth/fed/invites`, `POST /auth/fed/invites`, `DELETE /auth/fed/invites/{id}`, `GET /auth/fed/joins`, `POST /auth/fed/joins/{id}/approve`, `DELETE /auth/fed/joins/{id}`, `POST /auth/fed/flip`, `POST /auth/fed/root/handover`, `PUT /auth/fed/nodes/{node}/pins`, `GET /auth/user/sessions`, `POST /auth/user/revoke`
- @comps/Gate.svelte — links: `/app/auth/account`
- @stores/user.ts — http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

### Home.svelte — `home.html`

Always on (root + everything every screen drags in):
- Home.svelte — http: `GET /auth/logout`
- @stores/user.ts — http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

## chunk

### Index.svelte — island `/app/chunk`
(BASE = `/app/chunk` — the shell is the only member door; the old `/chunk/app` shape redirects here)

Routes:
- `BASE` → Views
  - `BASE/calendar` → Calendar
  - `BASE/alarms` → Alarms
  - `BASE/clock` → Clock
  - `BASE/table` → TableHtml
  - `BASE/emoji` → Emojis
  - `BASE/conflicts` → Conflicts
  - `BASE/well/:?id` → Well
  - `BASE/graph/:?id` → Graph
- `BASE/edit/:id` → Edit

Always on (root + everything every screen drags in):
- Index.svelte — gate: logged_in
- store.js — socket: `views/conflicts` · http: `PATCH /auth/user`, `DELETE /chunk/chunks`, `POST /chunk/search`, `PUT /chunk/chunks`, `GET /auth/user/{user}/photo`
- @comps/Gate.svelte — links: `/app/auth/account`
- @stores/media.ts — http: `POST /media/media`
- @stores/socket.ts — socket: `user`
- @stores/user.ts — http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

**Views** — `BASE`
- comps/Drawer.svelte — links: `BASE/clock/`, `BASE/table/`, `BASE/emoji/`, `BASE/well/`, `BASE/conflicts`, `BASE/graph/`
- pages/Notes.svelte — socket: `views/notes`
- pages/Search.svelte — links: `BASE/well/{chunk.id}`, `https://en.wikipedia.org/wiki/Regular_expression`, `https://docs.rs/regex/latest/regex/#usage`
- pages/Views.svelte — links: `BASE/`, `BASE/well/`
- @comps/Identity.svelte — links: `/app/auth/account`

**Alarms** — `BASE/alarms`
- pages/Alarms.svelte — links: `https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/alarms`

**Conflicts** — `BASE/conflicts`
- pages/Conflicts.svelte — socket: `chunks/{open.id}/value`, `chunks/{original_id}/value`

**Well** — `BASE/well/:?id`
- pages/Well.svelte — socket: `views/well{id ? "/" + id : ""}` · links: `BASE/well/{parent.id || ""}`

**Graph** — `BASE/graph/:?id`
- pages/Graph.svelte — socket: `views/graph{id ? "/" + id : ""}`

**Edit** — `BASE/edit/:id`
- comps/ChunkDetails.svelte — socket: `chunks/{id}`
- pages/Edit.svelte — socket: `chunks/{_id}/value`, `chunks/{_id}/value/diff`, `chunks/{_id}`
- store.js — http: `GET /auth/user`, `DELETE /media/media/{id}`, `PATCH /media/media/{id}`
- @comps/AllSelectable.svelte — socket: `views/all/paged`

Shared by several screens:
- comps/ChunkCard.svelte — links: `BASE/conflicts`

### Home.svelte — `home.html`

### Preview.svelte — `preview.html`

Routes:
- `BASE` → (inline)
- `BASE/preview/:id` → Preview

**Preview** — `BASE/preview/:id`
- pages/Preview.svelte — socket: `chunks/{id}/value`
- store.js — socket: `views/conflicts` · http: `PATCH /auth/user`, `DELETE /chunk/chunks`, `POST /chunk/search`, `PUT /chunk/chunks`, `GET /auth/user/{user}/photo`
- @stores/media.ts — http: `POST /media/media`
- @stores/socket.ts — socket: `user`
- @utils/utils.js — http: `GET /auth/logout`

## emojis

### Index.svelte — `index.html`

Routes:
- `BASE` → Emojis

## login

### Login.svelte — `index.html`

Routes:
- `BASE/invite` → Invite
- `BASE` → (inline)
- `BASE/reset` → (inline)
- `BASE/register` → (inline)

Always on (root + everything every screen drags in):
- Login.svelte — http: `POST /auth/login`, `POST /auth/reset`, `POST /auth/register` · links: `./`, `register`, `reset`, `/login`

**Invite** — `BASE/invite`
- Invite.svelte — http: `GET /auth/invite`, `POST /auth/invite`

## media

### Index.svelte — island `/app/media`
(BASE = `/app/media` — the shell is the only member door; the old `/media/app` shape redirects here)

Routes:
- `BASE` → All

Always on (root + everything every screen drags in):
- Details.svelte — socket: `media/{_id}` · links: `/media/media/{media.id}?raw=true`
- Index.svelte — gate: logged_in · socket: `tasks`
- store.js — http: `GET /auth/user`, `DELETE /media/media/{id}`, `PATCH /media/media/{id}`
- @comps/Gate.svelte — links: `/app/auth/account`
- @comps/Identity.svelte — links: `/app/auth/account`
- @stores/media.ts — http: `POST /media/media`
- @stores/socket.ts — socket: `user`
- @stores/user.ts — http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

**All** — `BASE`
- All.svelte — socket: `views/all/paged`

## play

### Index.svelte — `index.html`

Routes:
- `BASE/hue` → Hue
- `BASE/gears` → Gears
- `BASE/atoms` → AtomsPlay
- `BASE` → Door

Always on (root + everything every screen drags in):
- Index.svelte — links: `./`

**Hue** — `BASE/hue`
- Hue.svelte — links: `#top`

Shared by several screens:
- @comps/gears/Rim.svelte — links: `#rim-top`, `#rim-bottom`

## samn

### Index.svelte — `index.html`

Routes:
- `BASE/node/:id` → NodeDetails
- `BASE/schedule` → Schedule
- `BASE` → All

Always on (root + everything every screen drags in):
- Index.svelte — gate: super · socket: `commands` · links: `./`, `schedule`
- store.js — http: `POST /command`
- @comps/Gate.svelte — links: `/app/auth/account`
- @stores/socket.ts — socket: `user`
- @stores/user.ts — http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

**NodeDetails** — `BASE/node/:id`
- Limb.svelte — socket: `views/nodes/{node_id}/{limb_id}/{$period}/{$limit}`
- NodeDetails.svelte — socket: `views/nodes/{id}`

**Schedule** — `BASE/schedule`
- Schedule.svelte — socket: `schedule`

**All** — `BASE`
- All.svelte — socket: `views/nodes`
- Node.svelte — socket: `commands` · links: `node/{node.id}`

## talebox

### Home.svelte — island `/app`, `home.html`
(BASE = `/app` — the shell is the only member door; the old `/talebox/app` shape redirects here)

Always on (root + everything every screen drags in):
- Home.svelte — links: `/app/chunk/conflicts`, `/app/auth`, `/chunk/export`, `/`
- Safety.svelte — links: `/app/vreji`
- @comps/Identity.svelte — links: `/app/auth/account`
- @comps/gears/Rim.svelte — links: `#rim-top`, `#rim-bottom`
- @stores/user.ts — http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

### @comps/SyncStatus.svelte — `home.html`

Always on (root + everything every screen drags in):
- @stores/socket.ts — socket: `user`
- @utils/utils.js — http: `GET /auth/logout`

### GuestFed.svelte — `home.html`

### HomeLocal.svelte — `home.html`

Always on (root + everything every screen drags in):
- HomeLocal.svelte — links: `run.html`, `/login`

### Shell.svelte — `shell.html`

Always on (root + everything every screen drags in):
- Home.svelte — links: `/app/chunk/conflicts`, `/app/auth`, `/chunk/export`, `/`
- Safety.svelte — links: `/app/vreji`
- @comps/Identity.svelte — links: `/app/auth/account`
- @comps/Machine.svelte — links: `#{arc_id}`
- @comps/gears/Rim.svelte — links: `#rim-top`, `#rim-bottom`
- @stores/socket.ts — socket: `user`
- @stores/user.ts — http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

## vreji

### Index.svelte — island `/app/vreji`
(BASE = `/app/vreji` — the shell is the only member door; the old `/vreji/app` shape redirects here)

Always on (root + everything every screen drags in):
- Index.svelte — gate: super
- Watch.svelte — links: `/app/auth`
- store.js — http: `GET /vreji/safety`, `GET /vreji/query`, `GET /vreji/series`, `GET /vreji/records`
- @comps/Gate.svelte — links: `/app/auth/account`
- @stores/user.ts — http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

## zarci

### Index.svelte — `index.html`

Routes:
- `BASE/` → Home
- `BASE/cart` → Cart
- `BASE/products/nrf24` → Nrf24

Always on (root + everything every screen drags in):
- Index.svelte — links: `products/nrf24`, `/`, `cart`
- @stores/media.ts — http: `POST /media/media`
- @stores/socket.ts — socket: `user`
- @utils/utils.js — http: `GET /auth/logout`

**Home** — `BASE/`
- Home.svelte — links: `http://logji.com`, `products/nrf24`, `https://talebox.dev`

## Link check

Every static `/app` and BASE-relative link matches a known route.
