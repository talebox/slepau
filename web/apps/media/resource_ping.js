/**
 * What a bare resource ping (`{resource}`, no `value` — a broadcast, not a
 * reply) means for `store.js`'s socket, kept pure and network-free so
 * `node --test` can hold the routing without a live `MediaDB` (which dials
 * a socket at construction and needs a browser `window` — `store.js`'s own
 * precedent, `views.js`'s lazy `net()` import).
 *
 * `"media"` is any record changing, so both the views room and the raw
 * timeline are stale; `"views"` is a view's own edit — a rename, a
 * membership or layout change, a fence in/out (`docs/kurji.md`'s views:
 * `PATCH /media/views/{id}`, `POST .../fence`) — the views room alone is
 * stale, the timeline isn't. Anything else starting with `media` is a
 * per-record ping (`media/<id>`), routed to that one subscription instead
 * of a whole-room refresh.
 */
export const ping_effects = (resource) => ({
	views: resource === "media" || resource === "views",
	timeline: resource === "media",
	record: resource !== "media" && resource !== "views" && resource?.startsWith("media") ? resource : undefined,
})
