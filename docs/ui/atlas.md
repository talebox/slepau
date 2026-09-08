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
  - `BASE/users` → Users
  - `BASE/invites` → Invites
  - `BASE/settings` → Settings
  - `BASE/fed` → Federation
  - `BASE/fed/how` → How

**Account** — `BASE/account`
- Account.svelte — gate: logged_in · http: `POST /media/media`, `PATCH /auth/user` · links: `/#change-node`
- @utils/updates.js — http: `GET /release/latest`

**AdminPanel** — `BASE`
- AdminPanel.svelte — gate: admin

**Desk** — `BASE`
- Desk.svelte — links: `BASE/fed`, `BASE/users`, `BASE/invites`, `BASE/settings`

**Users** — `BASE/users`
- Users.svelte — links: `BASE/invites`

**Invites** — `BASE/invites`
- Invites.svelte — links: `BASE/users`

**Federation** — `BASE/fed`
- Federation.svelte — links: `BASE/fed/how`

**How** — `BASE/fed/how`
- How.svelte — links: `BASE/fed`

Shared by several screens:
- store.js — http: `GET /auth/desk`, `GET /auth/users`, `POST /auth/users/{user_id}/revoke`, `POST /auth/users`, `PATCH /auth/users/{user_id}`, `DELETE /auth/users/{user_id}`, `POST /auth/users/{user_id}/reclaim`, `GET /auth/invites`, `POST /auth/invites`, `DELETE /auth/invites/{id}`, `POST /auth/services`, `GET /auth/settings`, `PUT /auth/settings`, `GET /auth/fed`, `GET /auth/fed/invites`, `POST /auth/fed/invites`, `DELETE /auth/fed/invites/{id}`, `GET /auth/fed/joins`, `POST /auth/fed/joins/{id}/approve`, `DELETE /auth/fed/joins/{id}`, `POST /auth/fed/flip`, `POST /auth/fed/root/handover`, `PUT /auth/fed/nodes/{node}/pins`, `GET /auth/user/sessions`, `POST /auth/user/revoke`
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
  - `BASE/trash` → Trash
  - `BASE/history/:id` → History
  - `BASE/well/:?id` → Well
  - `BASE/graph/:?id` → Graph
- `BASE/edit/:id` → Edit

Always on (root + everything every screen drags in):
- Index.svelte — gate: logged_in
- store.js — socket: `views/conflicts` · http: `DELETE /chunk/chunks`, `POST /chunk/search`, `PUT /chunk/chunks`, `GET /auth/user/{user}/photo`
- @comps/Gate.svelte — links: `/app/auth/account`
- @stores/media.ts — http: `POST /media/media`
- @stores/socket.ts — socket: `user` · http: `GET /auth/user`
- @stores/user.ts — http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

**Views** — `BASE`
- comps/Drawer.svelte — links: `BASE/clock/`, `BASE/table/`, `BASE/emoji/`, `BASE/well/`, `BASE/conflicts`, `BASE/graph/`, `BASE/trash`
- pages/Notes.svelte — socket: `views/notes`
- pages/Views.svelte — links: `BASE/`, `BASE/well/`
- @comps/Identity.svelte — links: `/app/auth/account`

**Alarms** — `BASE/alarms`
- pages/Alarms.svelte — links: `https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/alarms`

**Conflicts** — `BASE/conflicts`
- pages/Conflicts.svelte — socket: `chunks/{open.id}/value`, `chunks/{original_id}/value`

**Trash** — `BASE/trash`
- pages/Trash.svelte — socket: `views/trash` · links: `{at(`/history/${row.id}`)}`, `BASE/history/{row.id}`

**History** — `BASE/history/:id`
- pages/History.svelte — socket: `chunks/{id}/history`, `chunks/{id}/value`, `views/trash` · http: `GET /chunk/history/{id_}`, `GET /chunk/history/{id}/{n}`

**Well** — `BASE/well/:?id`
- pages/Well.svelte — socket: `views/well{id ? "/" + id : ""}` · links: `BASE/well/{parent.id || ""}`, `BASE/trash`

**Graph** — `BASE/graph/:?id`
- pages/Graph.svelte — socket: `views/graph{id ? "/" + id : ""}`

**Edit** — `BASE/edit/:id`
- comps/ChunkDetails.svelte — socket: `chunks/{id}`
- pages/Edit.svelte — socket: `chunks/{_id}/value`, `chunks/{_id}/value/diff`, `chunks/{_id}` · links: `BASE/edit/{id}`, `BASE/history/{_id}`
- store.js — http: `GET /lanli/search`, `POST /lanli/guesses`, `GET /media/timeline`, `DELETE /media/media/{id}`, `PATCH /media/media/{id}`, `GET /media/media/{id}/refs`, `POST /media/refs`, `GET /media/media/{id}/spots`, `GET /chunk/chunks/{id}`
- @comps/AllSelectable.svelte — socket: `views/all/paged`

Shared by several screens:
- comps/ChunkCard.svelte — links: `BASE/conflicts`
- comps/Receipts.svelte — socket: `views/trash` · links: `BASE/trash`

### Home.svelte — `home.html`

### Preview.svelte — `preview.html`

Routes:
- `BASE` → (inline)
- `BASE/preview/:id` → Preview

**Preview** — `BASE/preview/:id`
- pages/Preview.svelte — socket: `chunks/{id}/value` · links: `BASE/edit/{id}`
- store.js — socket: `views/conflicts` · http: `DELETE /chunk/chunks`, `POST /chunk/search`, `PUT /chunk/chunks`, `GET /auth/user/{user}/photo`
- @stores/media.ts — http: `POST /media/media`
- @stores/socket.ts — socket: `user` · http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

## emojis

### Index.svelte — `index.html`

Routes:
- `BASE` → Emojis

## login

### Login.svelte — `index.html`

Always on (root + everything every screen drags in):
- Invite.svelte — http: `GET /auth/invite`, `POST /auth/invite`
- Login.svelte — http: `POST /auth/login`, `POST /auth/reset` · links: `/login`, `/login/reset`

## media

### Index.svelte — island `/app/media`
(BASE = `/app/media` — the shell is the only member door; the old `/media/app` shape redirects here)

Routes:
- `BASE/attic/*rest` → Attic
- `BASE/albums/*rest` → Albums
- `BASE/views/*rest` → Views
- `BASE` → All

Always on (root + everything every screen drags in):
- Details.svelte — socket: `media/{_id}` · http: `GET /lanli/about`
- Index.svelte — gate: logged_in · socket: `tasks` · http: `GET /lanli/stats`
- Inspector.svelte — http: `POST /lanli/when`, `POST /lanli/told`, `DELETE /lanli/told/{told_id}`, `PATCH /media/media/{media.id}` · links: `/app/chunk/edit/{n.id}`, `/media/media/{media.id}?raw=true`
- store.js — http: `GET /lanli/search`, `POST /lanli/guesses`, `GET /media/timeline`, `DELETE /media/media/{id}`, `PATCH /media/media/{id}`, `GET /media/media/{id}/refs`, `POST /media/refs`, `GET /media/media/{id}/spots`, `GET /chunk/chunks/{id}`
- @comps/Gate.svelte — links: `/app/auth/account`
- @comps/Identity.svelte — links: `/app/auth/account`
- @stores/media.ts — http: `POST /media/media`
- @stores/socket.ts — socket: `user` · http: `GET /auth/user`
- @stores/user.ts — http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

**Albums** — `BASE/albums/*rest`
- Albums.svelte — links: `/app/chunk/edit/{album_id}`

**Views** — `BASE/views/*rest`
- ViewBuilder.svelte — http: `GET /lanli/stats`, `GET /lanli/vocabulary`
- Views.svelte — socket: `views`

**All** — `BASE`
- All.svelte — socket: `views/all/paged`

Shared by several screens:
- albums.js — http: `POST /chunk/search`, `GET /chunk/chunks/{id}`, `GET /chunk/chunks/{candidate}`, `PUT /chunk/chunks`
- views.js — http: `GET /media/views`, `GET /media/views/{id}`, `POST /media/views`, `PATCH /media/views/{id}`, `DELETE /media/views/{id}`, `POST /media/views/{id}/fence`, `GET /media/views/{id}/edge`

## play

### Index.svelte — `index.html`

Routes:
- `BASE/hue` → Hue
- `BASE/gears` → Gears
- `BASE/atoms` → AtomsPlay
- `BASE/fed` → FedPlay
- `BASE/marks` → Marks
- `BASE` → Door

Always on (root + everything every screen drags in):
- Index.svelte — links: `./`

**Hue** — `BASE/hue`
- Hue.svelte — links: `#top`

Shared by several screens:
- @comps/gears/Rim.svelte — links: `#rim-top`, `#rim-bottom`
- @stores/user.ts — http: `GET /auth/user`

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
- @stores/socket.ts — socket: `user` · http: `GET /auth/user`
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
- @utils/updates.js — http: `GET /release/latest`
- @utils/utils.js — http: `GET /auth/logout`

### @comps/SyncStatus.svelte — `home.html`

Always on (root + everything every screen drags in):
- @stores/socket.ts — socket: `user` · http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

### HomeLocal.svelte — `home.html`

Always on (root + everything every screen drags in):
- HomeLocal.svelte — links: `run.html`, `/login`

### Run.svelte — `run.html`

Always on (root + everything every screen drags in):
- Run.svelte — http: `GET /release/latest` · links: `/release/latest`, `/`

### Shell.svelte — `shell.html`

Always on (root + everything every screen drags in):
- Home.svelte — links: `/app/chunk/conflicts`, `/app/auth`, `/chunk/export`, `/`
- Safety.svelte — links: `/app/vreji`
- @comps/Identity.svelte — links: `/app/auth/account`
- @comps/Machine.svelte — links: `#{arc_id}`
- @comps/gears/Rim.svelte — links: `#rim-top`, `#rim-bottom`
- @stores/socket.ts — socket: `user` · http: `GET /auth/user`
- @stores/user.ts — http: `GET /auth/user`
- @utils/updates.js — http: `GET /release/latest`
- @utils/utils.js — http: `GET /auth/logout`

## tavla

### Index.svelte — island `/app/tavla`
(BASE = `/app/tavla` — the shell is the only member door; the old `/tavla/app` shape redirects here)

Always on (root + everything every screen drags in):
- Index.svelte — gate: logged_in
- store.js — socket: `conversations`, `user`, `conversations/{$id}` · http: `POST /tavla/v1/chat/completions`, `PATCH /tavla/conversations/{id}`, `PATCH /tavla/user`, `DELETE /tavla/conversations/{id}`, `DELETE /tavla/conversations/{id}/turn`
- @comps/Gate.svelte — links: `/app/auth/account`
- @stores/socket.ts — socket: `user` · http: `GET /auth/user`
- @stores/user.ts — http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

## vreji

### Index.svelte — island `/app/vreji`
(BASE = `/app/vreji` — the shell is the only member door; the old `/vreji/app` shape redirects here)

Always on (root + everything every screen drags in):
- Index.svelte — gate: super
- Watch.svelte — links: `/app/auth`
- store.js — http: `GET /vreji/safety`, `GET /vreji/query`, `GET /vreji/series`, `GET /vreji/records`, `GET {door_of("media")}/breakdown`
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
- @stores/socket.ts — socket: `user` · http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

**Home** — `BASE/`
- Home.svelte — links: `http://logji.com`, `products/nrf24`, `https://talebox.dev`

## Link check

Every static `/app` and BASE-relative link matches a known route.
