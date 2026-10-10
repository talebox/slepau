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
 * The room's local copy of the facts (`docs/room.md` §2) is stale whenever
 * a record changed (`media`), the tree moved (`tree` — places, machines,
 * the mtime clock), or an ingest landed blobs or paths (`ingest/*`); the
 * rule says which of three asks that staleness is worth, and the two
 * `ingest` spellings are the only ones the box broadcasts
 * (`slepau/kurji/src/ingest.rs`: `ingest/blobs` when a batch lands,
 * `ingest/tree` when the journal names one):
 *
 * - `snapshot` — the **whole re-pull** (`snapshot.js`'s `load_snapshot`):
 *   the facts pages, `/kurji/marks` and the whole places walk. Only a
 *   record's own change (`media`) or a canonical tree move (`tree`)
 *   justifies that; **an ingest is never a snapshot trigger any more**
 *   (`docs/ingest_status.md` §6 — a `dacru` ingest used to cost the room a
 *   whole-snapshot re-pull every 2 s, places walk included, for a run
 *   card).
 * - `facts` — the **facts pages alone** (`snapshot.js`'s `refresh_facts`),
 *   no places walk, no marks. The naming leg (`ingest/tree`) is the only
 *   ping that makes records newly visible: a record lands nameless and
 *   joins the facts when its tree leg names it (`docs/anchor.md` §ingest).
 * - `runs` — the run view's **own one-ask door** (`GET
 *   /kurji/ingest/runs`, `snapshot.js`'s `refresh_runs`): one request, one
 *   pass over the asker's own records. The card's numbers come from that
 *   door and nowhere else — one number, one source.
 *
 * A view's own edit doesn't touch the facts, and neither an island that
 * never opened the room nor one asking over an unknown resource pays for
 * any of the three.
 */
export const ping_effects = (resource) => ({
	views: resource === "media" || resource === "views",
	snapshot: resource === "media" || resource === "tree",
	facts: resource === "ingest/tree",
	runs: resource === "ingest/blobs" || resource === "ingest/tree",
	record: resource !== "media" && resource !== "views" && resource?.startsWith("media") ? resource : undefined,
})
