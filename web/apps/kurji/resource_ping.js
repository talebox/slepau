/**
 * What a bare resource ping (`{resource}`, no `value` — a broadcast, not a
 * reply) means for `store.js`'s socket, kept pure and network-free so
 * `node --test` can hold the routing without a live `MediaDB` (which dials
 * a socket at construction and needs a browser `window` — `store.js`'s own
 * precedent, `views.js`'s lazy `net()` import).
 *
 * `"views"` is a view's own edit — a rename, a membership or layout
 * change, a fence in/out (`docs/kurji.md`'s views: `PATCH
 * /kurji/views/{id}`, `POST .../fence`) — the shelf and the tabs are
 * stale, **and the room too**: the listing it already holds (`Room`'s
 * `list$`) re-asks on the ping, and the loaded record is re-read from it
 * (`save.js`'s `listed_record`) so a second tab's edit or fence becomes
 * visible without waiting for a refusal. Anything else starting with
 * `media` is a per-record ping
 * (`media/<id>`), routed to that one subscription instead of a
 * whole-room refresh.
 *
 * `snapshot` is the room's local copy of the facts (`docs/room.md` §2):
 * stale whenever a record changed (`media`), the tree moved (`tree` —
 * places, machines, the mtime clock), or an ingest landed blobs or paths
 * (`ingest/*`). A view's own edit doesn't touch the facts.
 */
export const ping_effects = (resource) => ({
	views: resource === "media" || resource === "views",
	snapshot:
		resource === "media" || resource === "tree" || !!resource?.startsWith("ingest/"),
	record: resource !== "media" && resource !== "views" && resource?.startsWith("media") ? resource : undefined,
})
