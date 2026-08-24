# UI atlas

What each screen shows, extracted from a dedicated Parcel build —
regenerate with `atlas render` (web/atlas/). Do not edit by hand.

- routes are `BASE`-relative; an island's BASE is its `/app/...` prefix
  in the shell and `/<app>/app` behind its own door (`@utils/base`).
- `{expr}` marks a dynamic part of a resource, endpoint or link.
- facts sit on the file that holds them; a screen lists only what is
  reachable from it alone, the rest is under "always on" or "shared".

## auth

### Index.svelte — island `/app/auth`
(BASE = `/app/auth` in the shell, `/auth/app` behind its own door)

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

**Users** — `BASE/sites/:site_id/users`
- Users.svelte — links: `BASE/sites/{site_id}/invites`

**Invites** — `BASE/sites/:site_id/invites`
- Invites.svelte — links: `BASE/sites/{site_id}/users`

**Federation** — `BASE/fed`
- Federation.svelte — links: `BASE/fed/how`, `BASE/fed/{path}`

**How** — `BASE/fed/how`
- How.svelte — links: `BASE/fed/root`, `BASE/fed/flip`, `BASE/fed`

**NodeInvites** — `BASE/fed/invites`
- NodeInvites.svelte — links: `BASE/fed/how`, `BASE/fed/root`

**Flip** — `BASE/fed/flip`
- Flip.svelte — links: `BASE/fed/how`

**RootKey** — `BASE/fed/root`
- RootKey.svelte — links: `BASE/fed/how`

Shared by several screens:
- store.js — http: `GET /auth/desk`, `GET /auth/sites`, `POST /auth/sites`, `PUT /auth/sites/{site_id}`, `DELETE /auth/sites/{site_id}`, `GET /auth/sites/{site_id}/users`, `POST /auth/sites/{site_id}/users/{user_id}/revoke`, `POST /auth/sites/{site_id}/users`, `PATCH /auth/sites/{site_id}/users/{user_id}`, `DELETE /auth/sites/{site_id}/users/{user_id}`, `GET /auth/sites/{site_id}/invites`, `POST /auth/sites/{site_id}/invites`, `DELETE /auth/sites/{site_id}/invites/{id}`, `POST /auth/sites/{site_id}/services`, `GET /auth/admins`, `POST /auth/admins/{user_id}/revoke`, `POST /auth/admins`, `PUT /auth/admins/{user_id}`, `DELETE /auth/admins/{user_id}`, `GET /auth/fed`, `GET /auth/fed/invites`, `POST /auth/fed/invites`, `DELETE /auth/fed/invites/{id}`, `GET /auth/fed/joins`, `POST /auth/fed/joins/{id}/approve`, `DELETE /auth/fed/joins/{id}`, `POST /auth/fed/flip`, `POST /auth/fed/root/handover`, `PUT /auth/fed/nodes/{node}/pins`, `GET /auth/user/sessions`, `POST /auth/user/revoke`
- @comps/Gate.svelte — links: `/app/auth/account`

### Home.svelte — `home.html`

## chunk

### Index.svelte — island `/app/chunk`
(BASE = `/app/chunk` in the shell, `/chunk/app` behind its own door)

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
- store.js — http: `DELETE /media/media/{id}`, `PATCH /media/media/{id}`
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
(BASE = `/app/media` in the shell, `/media/app` behind its own door)

Routes:
- `BASE` → All

Always on (root + everything every screen drags in):
- Details.svelte — socket: `media/{_id}` · links: `/media/media/{media.id}?raw=true`
- Index.svelte — gate: logged_in · socket: `tasks`
- store.js — http: `DELETE /media/media/{id}`, `PATCH /media/media/{id}`
- @comps/Gate.svelte — links: `/app/auth/account`
- @comps/Identity.svelte — links: `/app/auth/account`
- @stores/media.ts — http: `POST /media/media`
- @stores/socket.ts — socket: `user`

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
(BASE = `/app` in the shell, `/talebox/app` behind its own door)

Always on (root + everything every screen drags in):
- Home.svelte — links: `/app/chunk/conflicts`, `/app/auth`, `/chunk/export`, `/`
- Safety.svelte — links: `/app/vreji`
- @comps/Identity.svelte — links: `/app/auth/account`
- @comps/gears/Rim.svelte — links: `#rim-top`, `#rim-bottom`

### @comps/SyncStatus.svelte — `home.html`

Always on (root + everything every screen drags in):
- @stores/socket.ts — socket: `user`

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

## vreji

### Index.svelte — island `/app/vreji`
(BASE = `/app/vreji` in the shell, `/vreji/app` behind its own door)

Always on (root + everything every screen drags in):
- Index.svelte — gate: super
- Watch.svelte — links: `/app/auth`
- store.js — http: `GET {API}/safety`, `GET {API}/query`, `GET {API}/series`, `GET {API}/records`
- @comps/Gate.svelte — links: `/app/auth/account`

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

**Home** — `BASE/`
- Home.svelte — links: `http://logji.com`, `products/nrf24`, `https://talebox.dev`

## Link check

Every static `/app` and BASE-relative link matches a known route.
