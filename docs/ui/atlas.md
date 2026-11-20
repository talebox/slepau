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
  - `BASE/settings` → Gate + Settings
  - `BASE/fed` → Gate + Federation
  - `BASE/fed/how` → Gate + How

Always on (root + everything every screen drags in):
- @utils/utils.js — http: `GET /auth/logout`

**Account** — `BASE/account`
- Account.svelte — gate: logged_in · http: `POST /kurji/kurji`, `PATCH /auth/user` · links: `/chunk/export`, `/#change-node`
- @utils/updates.js — http: `GET /release/latest`

**AdminPanel** — `BASE`
- AdminPanel.svelte — gate: admin, super

**Desk** — `BASE`
- Desk.svelte — links: `BASE/fed`, `BASE/users`, `BASE/invites`, `BASE/settings`

**Users** — `BASE/users`
- Users.svelte — links: `BASE/invites`

**Invites** — `BASE/invites`
- Invites.svelte — links: `BASE/users`

**Gate** — `BASE/settings`, `BASE/fed`, `BASE/fed/how`
- @comps/Gate.svelte — links: `/app/auth/account`

**Federation** — `BASE/fed`
- Federation.svelte — links: `BASE/fed/how`

**How** — `BASE/fed/how`
- How.svelte — links: `BASE/fed`

Shared by several screens:
- store.js — http: `GET /auth/desk`, `GET /auth/users`, `POST /auth/users/{user_id}/revoke`, `POST /auth/users`, `PATCH /auth/users/{user_id}`, `DELETE /auth/users/{user_id}`, `POST /auth/users/{user_id}/reclaim`, `GET /auth/invites`, `POST /auth/invites`, `DELETE /auth/invites/{id}`, `POST /auth/services`, `GET /auth/settings`, `PUT /auth/settings`, `GET /auth/fed`, `GET /auth/fed/wake`, `GET /auth/fed/invites`, `POST /auth/fed/invites`, `DELETE /auth/fed/invites/{id}`, `GET /auth/fed/joins`, `POST /auth/fed/joins/{id}/approve`, `DELETE /auth/fed/joins/{id}`, `POST /auth/fed/flip`, `POST /auth/fed/address`, `POST /auth/fed/root/handover`, `PUT /auth/fed/nodes/{node}/pins`, `GET /auth/user/sessions`, `POST /auth/user/revoke`
- @stores/user.ts — http: `GET /auth/user`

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
  - `BASE/conflicts` → Conflicts
  - `BASE/trash` → Trash
  - `BASE/history/:id` → History
  - `BASE/well/:?id` → Well
  - `BASE/graph/:?id` → Graph
  - `BASE/notes` → Notes
- `BASE/edit/:id` → Edit

Always on (root + everything every screen drags in):
- Index.svelte — gate: logged_in
- store.js — socket: `views/conflicts`, `views/notes` · http: `POST /chunk/read`, `DELETE /chunk/chunks`, `POST /chunk/search`, `GET /auth/user/{user}/photo`
- @comps/Gate.svelte — links: `/app/auth/account`
- @stores/media.ts — http: `POST /kurji/kurji`
- @stores/socket.ts — socket: `{resource}`, `user` · http: `GET /auth/user`
- @stores/user.ts — http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

**Views** — `BASE`
- comps/Drawer.svelte — links: `BASE/notes/`, `BASE/well/`, `BASE/conflicts`, `BASE/graph/`, `BASE/trash`
- pages/Views.svelte — links: `BASE/`, `{at("/well/")}{query}`, `BASE/well/`
- @comps/Identity.svelte — links: `/app/auth/account`

**Alarms** — `BASE/alarms`
- pages/Alarms.svelte — links: `https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/alarms`

**Trash** — `BASE/trash`
- pages/Trash.svelte — socket: `views/trash` · links: `{at(`/history/${row.id}`)}`, `BASE/history/{row.id}`

**History** — `BASE/history/:id`
- pages/History.svelte — socket: `chunks/{id}/history`, `chunks/{id}/value`, `views/trash`, `chunks/{id}` · http: `GET /chunk/history/{id_}`, `GET /chunk/history/{id}/{n}`

**Well** — `BASE/well/:?id`
- pages/Well.svelte — links: `BASE/well/{up}`, `BASE/well/{parent.id || ""}`, `BASE/trash`

**Notes** — `BASE/notes`
- pages/Notes.svelte — socket: `views/notes`

**Edit** — `BASE/edit/:id`
- comps/ChunkDetails.svelte — socket: `chunks/{id}`
- comps/FieldEditor.svelte — http: `GET /auth/fed`
- comps/MediaPicker.svelte — socket: `views/{asked}/paged`
- pages/Edit.svelte — socket: `chunks/{_id}/value`, `chunks/{_id}/value/diff`, `chunks/{_id}` · links: `BASE/edit/{cid}`
- anchors.js — http: `POST /kurji/colours`, `GET /kurji/anchors`
- lens.js — links: `BASEmonth`, `BASEyear`
- librarian.js — links: `BASEyear`, `BASEmonth`, `BASEday`
- snapshot.js — http: `GET /kurji/facts/mine`, `GET /kurji/ingest/runs`, `GET /kurji/marks`, `GET /kurji/facts/places`, `POST /kurji/members`
- store.js — socket: `views` · http: `DELETE /kurji/kurji/{id}`, `PATCH /kurji/kurji/{id}`, `GET /kurji/kurji/{id}/refs`, `POST /kurji/refs`, `GET /kurji/kurji/{id}/spots`, `GET /kurji/search`
- views.js — http: `GET /kurji/views`, `GET /kurji/views/{id}`, `POST /kurji/views`, `PATCH /kurji/views/{id}`, `DELETE /kurji/views/{id}`, `POST /kurji/views/{id}/fence`, `GET /kurji/views/{id}/edge`, `GET /kurji/vocabulary`, `GET /kurji/devices`

Shared by several screens:
- comps/ChunkCard.svelte — links: `BASE/conflicts`
- @utils/formatting.js — links: `/kurji/kurji/${id}?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k`, `/kurji/kurji/${id}`

### Home.svelte — `home.html`

### Preview.svelte — `preview.html`

Routes:
- `BASE` → (inline)
- `BASE/preview/:id` → Preview

**Preview** — `BASE/preview/:id`
- pages/Preview.svelte — links: `BASE/edit/{id}`
- store.js — socket: `views/conflicts`, `views/notes` · http: `POST /chunk/read`, `DELETE /chunk/chunks`, `POST /chunk/search`, `GET /auth/user/{user}/photo`
- @stores/media.ts — http: `POST /kurji/kurji`
- @stores/socket.ts — socket: `{resource}`, `user` · http: `GET /auth/user`
- @utils/formatting.js — links: `/kurji/kurji/${id}?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k`, `/kurji/kurji/${id}`
- @utils/utils.js — http: `GET /auth/logout`

## emojis

### Index.svelte — `index.html`

Routes:
- `BASE` → Emojis

Always on (root + everything every screen drags in):
- @utils/utils.js — http: `GET /auth/logout`

## kurji

### Index.svelte — island `/app/kurji`
(BASE = `/app/kurji` — the shell is the only member door; the old `/kurji/app` shape redirects here)

Routes:
- `BASE/attic/*rest` → Attic
- `BASE/albums/*rest` → Albums
- `BASE/views/*rest` → Views
- `BASE/new` → Room
- `BASE/v/:id` → Room
- `BASE/k/:id` → Record
- `BASE` → Room

Always on (root + everything every screen drags in):
- store.js — socket: `views/conflicts`, `views/notes` · http: `POST /chunk/read`, `DELETE /chunk/chunks`, `POST /chunk/search`, `GET /auth/user/{user}/photo`
- Details.svelte — socket: `media/{_id}` · http: `GET /kurji/about`
- Index.svelte — gate: logged_in · http: `GET /kurji/librarian`
- Inspector.svelte — http: `POST /kurji/when`, `POST /kurji/correct`, `POST /kurji/told`, `DELETE /kurji/told/{told_id}`, `PATCH /kurji/kurji/{media.id}` · links: `/kurji/kurji/{media.id}?raw=true`
- anchors.js — http: `POST /kurji/colours`, `GET /kurji/anchors`
- chats.js — socket: `conversations`
- lens.js — links: `BASEmonth`, `BASEyear`
- librarian.js — links: `BASEyear`, `BASEmonth`, `BASEday`
- snapshot.js — http: `GET /kurji/facts/mine`, `GET /kurji/ingest/runs`, `GET /kurji/marks`, `GET /kurji/facts/places`, `POST /kurji/members`
- store.js — socket: `views` · http: `DELETE /kurji/kurji/{id}`, `PATCH /kurji/kurji/{id}`, `GET /kurji/kurji/{id}/refs`, `POST /kurji/refs`, `GET /kurji/kurji/{id}/spots`, `GET /kurji/search`
- views.js — http: `GET /kurji/views`, `GET /kurji/views/{id}`, `POST /kurji/views`, `PATCH /kurji/views/{id}`, `DELETE /kurji/views/{id}`, `POST /kurji/views/{id}/fence`, `GET /kurji/views/{id}/edge`, `GET /kurji/vocabulary`, `GET /kurji/devices`
- @comps/Gate.svelte — links: `/app/auth/account`
- @comps/Identity.svelte — links: `/app/auth/account`
- @stores/media.ts — http: `POST /kurji/kurji`
- @stores/socket.ts — socket: `{resource}`, `user` · http: `GET /auth/user`
- @stores/user.ts — http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

**Albums** — `BASE/albums/*rest`
- Albums.svelte — links: `/app/chunk/edit/{album_id}`

**Views** — `BASE/views/*rest`
- Views.svelte — socket: `views`

**Room** — `BASE/new`, `BASE/v/:id`, `BASE`
- Room.svelte — socket: `views` · links: `BASE/new`

**Record** — `BASE/k/:id`
- Record.svelte — links: `BASE`

Shared by several screens:
- Tabs.svelte — socket: `views` · links: `BASE`, `BASE/new`
- albums.js — http: `POST /chunk/search`, `GET /chunk/chunks/{id}`, `GET /chunk/chunks/{candidate}`, `PUT /chunk/chunks`

## login

### Login.svelte — `index.html`

Always on (root + everything every screen drags in):
- Invite.svelte — http: `GET /auth/invite`, `POST /auth/invite`
- Login.svelte — http: `POST /auth/login`, `POST /auth/reset` · links: `/login`, `/login/reset`
- @utils/utils.js — http: `GET /auth/logout`

## play

### Index.svelte — `index.html`

Routes:
- `BASE/hue` → Hue
- `BASE/gears` → Gears
- `BASE/atoms` → AtomsPlay
- `BASE/fed` → FedPlay
- `BASE/marks` → Marks
- `BASE/pieces` → Pieces
- `BASE/strips` → Strips
- `BASE/audio/:?section` → Audio
- `BASE` → Door

Always on (root + everything every screen drags in):
- Index.svelte — links: `./`

**Hue** — `BASE/hue`
- Hue.svelte — links: `#top`

**Pieces** — `BASE/pieces`
- store.js — socket: `views/conflicts`, `views/notes` · http: `POST /chunk/read`, `DELETE /chunk/chunks`, `POST /chunk/search`, `GET /auth/user/{user}/photo`
- snapshot.js — http: `GET /kurji/facts/mine`, `GET /kurji/ingest/runs`, `GET /kurji/marks`, `GET /kurji/facts/places`, `POST /kurji/members`
- store.js — socket: `views` · http: `DELETE /kurji/kurji/{id}`, `PATCH /kurji/kurji/{id}`, `GET /kurji/kurji/{id}/refs`, `POST /kurji/refs`, `GET /kurji/kurji/{id}/spots`, `GET /kurji/search`
- views.js — http: `GET /kurji/views`, `GET /kurji/views/{id}`, `POST /kurji/views`, `PATCH /kurji/views/{id}`, `DELETE /kurji/views/{id}`, `POST /kurji/views/{id}/fence`, `GET /kurji/views/{id}/edge`, `GET /kurji/vocabulary`, `GET /kurji/devices`
- @stores/media.ts — http: `POST /kurji/kurji`
- @stores/socket.ts — socket: `{resource}`, `user` · http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

**Strips** — `BASE/strips`
- Strips.svelte — links: `/play`

**Audio** — `BASE/audio/:?section`
- Audio.svelte — links: `/play`

Shared by several screens:
- @comps/gears/Rim.svelte — links: `#rim-top`
- @stores/user.ts — http: `GET /auth/user`

## rilti

### Index.svelte — island `/app/rilti`
(BASE = `/app/rilti` — the shell is the only member door; the old `/rilti/app` shape redirects here)

Always on (root + everything every screen drags in):
- store.js — socket: `views/conflicts`, `views/notes` · http: `POST /chunk/read`, `DELETE /chunk/chunks`, `POST /chunk/search`, `GET /auth/user/{user}/photo`
- snapshot.js — http: `GET /kurji/facts/mine`, `GET /kurji/ingest/runs`, `GET /kurji/marks`, `GET /kurji/facts/places`, `POST /kurji/members`
- store.js — socket: `views` · http: `DELETE /kurji/kurji/{id}`, `PATCH /kurji/kurji/{id}`, `GET /kurji/kurji/{id}/refs`, `POST /kurji/refs`, `GET /kurji/kurji/{id}/spots`, `GET /kurji/search`
- views.js — http: `GET /kurji/views`, `GET /kurji/views/{id}`, `POST /kurji/views`, `PATCH /kurji/views/{id}`, `DELETE /kurji/views/{id}`, `POST /kurji/views/{id}/fence`, `GET /kurji/views/{id}/edge`, `GET /kurji/vocabulary`, `GET /kurji/devices`
- Index.svelte — gate: logged_in · http: `POST /rilti/played`, `GET /rilti/playlists`, `POST /rilti/playlist`, `POST /rilti/suggest`
- shelf.js — http: `POST /rilti/shelf`
- @comps/Gate.svelte — links: `/app/auth/account`
- @stores/media.ts — http: `POST /kurji/kurji`
- @stores/socket.ts — socket: `{resource}`, `user` · http: `GET /auth/user`
- @stores/user.ts — http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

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
- @stores/socket.ts — socket: `{resource}`, `user` · http: `GET /auth/user`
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
- Home.svelte — links: `/app/chunk/conflicts`, `/app/auth`, `/`
- Safety.svelte — links: `/app/vreji`
- @comps/Identity.svelte — links: `/app/auth/account`
- @comps/gears/Rim.svelte — links: `#rim-top`
- @stores/user.ts — http: `GET /auth/user`
- @utils/updates.js — http: `GET /release/latest`
- @utils/utils.js — http: `GET /auth/logout`

### @comps/SyncStatus.svelte — `home.html`

Always on (root + everything every screen drags in):
- @stores/socket.ts — socket: `{resource}`, `user` · http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

### HomeLocal.svelte — `home.html`

Always on (root + everything every screen drags in):
- HomeLocal.svelte — links: `run.html`, `/login`

### Run.svelte — `run.html`

Always on (root + everything every screen drags in):
- Run.svelte — http: `GET /release/latest` · links: `/release/latest`, `/`
- @utils/updates.js — http: `GET /release/latest`

### Shell.svelte — `shell.html`

Always on (root + everything every screen drags in):
- store.js — socket: `views/conflicts`, `views/notes` · http: `POST /chunk/read`, `DELETE /chunk/chunks`, `POST /chunk/search`, `GET /auth/user/{user}/photo`
- Home.svelte — links: `/app/chunk/conflicts`, `/app/auth`, `/`
- Safety.svelte — links: `/app/vreji`
- store/views.js — socket: `conversations`, `user`, `conversations/{$id}` · http: `GET /auth/user`, `POST /tavla/conversations/{body.conversation}/messages`, `POST /tavla/v1/chat/completions`, `GET /tavla/conversations/{id}/export`
- @comps/Identity.svelte — links: `/app/auth/account`
- @comps/Machine.svelte — links: `#{arc_id}`
- @comps/gears/Rim.svelte — links: `#rim-top`
- @stores/media.ts — http: `POST /kurji/kurji`
- @stores/socket.ts — socket: `{resource}`, `user` · http: `GET /auth/user`
- @stores/user.ts — http: `GET /auth/user`
- @utils/updates.js — http: `GET /release/latest`
- @utils/utils.js — http: `GET /auth/logout`

## tavla

### Index.svelte — island `/app/tavla`
(BASE = `/app/tavla` — the shell is the only member door; the old `/tavla/app` shape redirects here)

Always on (root + everything every screen drags in):
- views.js — http: `GET /kurji/views`, `GET /kurji/views/{id}`, `POST /kurji/views`, `PATCH /kurji/views/{id}`, `DELETE /kurji/views/{id}`, `POST /kurji/views/{id}/fence`, `GET /kurji/views/{id}/edge`, `GET /kurji/vocabulary`, `GET /kurji/devices`
- Index.svelte — gate: logged_in
- MediaPicker.svelte — socket: `views/{asked}/paged`
- lib/library.js — socket: `views`
- lib/markdown.js — links: `${src}`
- store/effort.js — http: `PATCH {API}/user`
- store/errors.js — http: `PATCH {API}/conversations/{id}`
- store/room.js — http: `GET /auth/fed`, `POST {API}/conversations/{id}/seen`, `PATCH {API}/conversations/{id}`, `DELETE {API}/conversations/{id}`
- store/turns.js — http: `DELETE {API}/conversations/{id}/turn`, `PATCH {API}/conversations/{id}`
- store/views.js — socket: `conversations`, `user`, `conversations/{$id}` · http: `GET /auth/user`, `POST /tavla/conversations/{body.conversation}/messages`, `POST /tavla/v1/chat/completions`, `GET /tavla/conversations/{id}/export`
- @comps/Gate.svelte — links: `/app/auth/account`
- @stores/media.ts — http: `POST /kurji/kurji`
- @stores/socket.ts — socket: `{resource}`, `user` · http: `GET /auth/user`
- @stores/user.ts — http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

## vreji

### Index.svelte — island `/app/vreji`
(BASE = `/app/vreji` — the shell is the only member door; the old `/vreji/app` shape redirects here)

Always on (root + everything every screen drags in):
- Index.svelte — gate: super
- Watch.svelte — links: `/app/auth`
- store.js — http: `GET /vreji/safety`, `GET /vreji/query`, `GET /vreji/series`, `GET /vreji/records`, `GET {door_of("kurji")}/breakdown`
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
- @stores/media.ts — http: `POST /kurji/kurji`
- @stores/socket.ts — socket: `{resource}`, `user` · http: `GET /auth/user`
- @utils/utils.js — http: `GET /auth/logout`

**Home** — `BASE/`
- Home.svelte — links: `http://logji.com`, `products/nrf24`, `https://talebox.dev`

## Link check

Static links that match no route this atlas knows:
- `BASEmonth` — kurji/lens.js
- `BASEyear` — kurji/lens.js
- `BASEyear` — kurji/librarian.js
- `BASEmonth` — kurji/librarian.js
- `BASEday` — kurji/librarian.js
