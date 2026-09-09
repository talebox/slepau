import { SocketDB } from "../../common/stores/socket"
import { make_socket } from "../../common/stores/bridge"
import { fetchE } from "@utils/network"
import { writable, get } from "svelte/store"
import notifications from "../../common/stores/notifications"
import { batch_upload } from "../../common/utils/utils"
import { fetchJson } from "../../common/utils/network"
import media from "../../common/stores/media"
import { setStatus } from "../../common/stores/status"
import { title_of } from "./refs"
import { hit_ids } from "./librarian"
import { ping_effects } from "./resource_ping"
import { empty_membership } from "./views"
import { cached, load_places, load_snapshot, prime } from "./snapshot"

export const editing_id$ = writable()
/** The room's *door*, not a place the user picks: "timeline" (the
 * default — your media by capture date) or "gallery" (the socket view:
 * search, docs/other facets, size sort — the asks the timeline door
 * doesn't speak). All.svelte derives it from the facets; no tab sets it. */
export const lens$ = writable("timeline")
export const search$ = writable("")
/** Kind facet ("" = all): image | video | audio | document | other */
export const kind$ = writable("")
/** "created" (newest first) or "size" (biggest first — take stock) */
export const sort$ = writable("created")
/** The ids the counter currently shows, in order — what the lightbox
 * walks with ←/→ so you never have to go back to the grid to move on. */
export const view_list$ = writable([])
/** What the librarian found for the search on screen —
 * `[{media, b3, name, caption, score}]` (`GET /lanli/search`). Empty
 * when nothing's searched, when it hasn't answered yet, and on a box
 * with no librarian at all. */
export const lanli_hits$ = writable([])
search$.subscribe((s) => {
	if (!s) lanli_hits$.set([])
})

// ── the room's question (docs/room.md §1–§3) ───────────────────────────

/** A blank question — the Library: everything you own, both wings. */
export const blank_question = () => ({
	membership: empty_membership(),
	q: "",
	clock: "taken",
	order: "newest",
	layout: "flat",
})

/** The one question the room is asking — `{membership, q, clock, order,
 * layout}`, `engine.js`'s own shape. Module-scoped so switching to Albums
 * and back keeps the narrowing; the island's unmount resets it. */
export const question$ = writable(blank_question())
/** The saved view the question was loaded from — `null` is the Library.
 * Deciding what an edit *means* (PATCH or nothing) hangs off this. */
export const view_id$ = writable(null)
/** Whether the rail (the builder drawer) is open — browse vs build. */
export const rail_open$ = writable(false)

/**
 * The snapshot — the box's own facts, marks and places, `snapshot.js`'s
 * shape. `null` until the first pull; every update is a new object so
 * `engine.js`'s per-snap caches key off identity. Components sweep this;
 * only this store pulls it.
 */
export const snap$ = writable(cached())

let pulling = false
/**
 * Pull the whole snapshot (facts → marks → places), progressively: facts
 * pages land on `snap$` as they fold when nothing is on screen yet, so
 * first paint doesn't wait for the last page. A re-pull keeps the landed
 * member sets — stale beats blank, and the next ask refreshes them. A
 * failed pull leaves `snap$` alone and stays retryable.
 */
export async function pull_snapshot() {
	if (pulling) return
	pulling = true
	try {
		const old = get(snap$)
		let snap = await load_snapshot((partial) => {
			if (!old) snap$.set(partial)
		})
		if (old?.sets?.size) snap = prime({ ...snap, sets: old.sets })
		snap$.set(snap)
		snap$.set(await load_places(snap))
	} catch (err) {
		console.error("snapshot", err)
	} finally {
		pulling = false
	}
}

/** The mounting room's move: pull once, never twice. */
export const ensure_snapshot = () => {
	if (!get(snap$)) pull_snapshot()
}

/**
 * Asks the librarian in the person's own words, for the search that's
 * on screen. Resolves with whether the hit set changed (the caller
 * re-asks the view then); every failure is silence — a box without a
 * librarian still has a search.
 */
export const ask_librarian = (text) => {
	if (!text) {
		lanli_hits$.set([])
		return Promise.resolve(false)
	}
	return fetchE("/lanli/search", { query: { q: text, limit: 200 } })
		.then((v) => v.json())
		.then((rows) => {
			// A stale answer for a search that's already gone
			if (get(search$) !== text) return false
			const before = hit_ids(get(lanli_hits$)).join(" ")
			lanli_hits$.set(Array.isArray(rows) ? rows : [])
			return hit_ids(get(lanli_hits$)).join(" ") !== before
		})
		.catch(() => false)
}

/**
 * The bulk era guess for a page of the undated timeline (`POST
 * /lanli/guesses {b3s}` → `{<b3>: "YYYY"|"YYYYs"}`, `docs/lanli.md`'s
 * `when_guess`) — the timeline's soft bands (`librarian.js`'s
 * `era_bands`) asked for once per page, never per item. A hash that's
 * unowned, unknown or already dated is simply absent from the reply,
 * never an error; a box with no librarian, or one that's unreachable,
 * answers `{}` the same way — silence, not a failure.
 */
export const ask_guesses = (b3s) =>
	b3s.length
		? fetchJson("/lanli/guesses", { body: { b3s }, quiet: true })
				.then((v) => v.json())
				.catch(() => ({}))
		: Promise.resolve({})

/** One comfortable screenful — the paging unit. */
export const PAGE = 48

/** How long a burst of `media` pings folds into one view request. Must stay
 * above the grid's swap animation (300ms) so two never run at once. */
const VIEWS_COALESCE_MS = 400

/** How long a burst of pings folds into one snapshot re-pull. Wider than
 * the views' window: a pull is whole pages, not one ask, and an ingest
 * pings once per landed batch — the room repaints from the pull, so a
 * couple of seconds behind the box is honest and cheap. */
const SNAP_COALESCE_MS = 2000

/**
 * The one place a view query is built, so every path to the server —
 * subscription refresh, search, facet click, pagination — asks for the
 * same slice of the warehouse.
 *
 * A whole-list answer *replaces* the list, so it asks for as much as is
 * on screen (capped): a swap that shrank below the viewport blinked the
 * scrollbar out and refilled in bursts, re-packing the rows mid-
 * transition. Pagination overrides with one PAGE via `extra`.
 */
export const view_query = (extra = {}) => {
	const search = get(search$)
	const kind = get(kind$)
	const sort = get(sort$)
	const limit = Math.min(Math.max(PAGE, get(view_list$).length), 4 * PAGE)
	// The librarian's hits join the name hits — only ever beside a search
	const ids = search ? hit_ids(get(lanli_hits$)) : []
	return JSON.stringify({
		...(search ? { search } : {}),
		...(ids.length ? { ids } : {}),
		...(kind ? { kind } : {}),
		...(sort !== "created" ? { sort } : {}),
		limit,
		...extra,
	})
}

/**
 * Which views want to be told **where their records live** — the
 * `places` half of `CursorQuery`, which a `tree` layout needs and every
 * other one has no use for (`docs/kurji.md`, item 5). Off by default
 * because it costs the door one walk of the tree per page, so the
 * renderer that needs it says so and nobody else pays.
 *
 * Kept beside the query rather than passed through it: the socket
 * re-requests a subscription on its own (a reconnect, a resource ping),
 * and `request_for` is the one place that knows how, so it has to be
 * able to build the same question again without the component.
 */
const wants_places = new Set()
export const view_wants_places = (id, want) => {
	if (want) wants_places.add(id)
	else wants_places.delete(id)
}

/**
 * A membership view's own page (`views/{id}/paged`). The gallery's
 * facets are the *room's*, not the view's — a kind facet left on
 * somewhere else would quietly shrink a view that says it holds
 * everything, and a view that can't say what's in it is the one thing
 * `docs/kurji.md`'s honesty rule forbids. So this asks for the view,
 * whole, and nothing else. `CursorQuery`'s own default is ten, which is
 * a third of a screenful.
 */
export const view_page_query = (id) =>
	JSON.stringify({
		limit: 2 * PAGE,
		...(wants_places.has(id) ? { places: true } : {}),
	})

/**
 * One page of the timeline door (`GET /kurji/timeline`) — your media by
 * capture date, newest first, both wings. `query` speaks the door's
 * words: `limit`, `before` (the echo of the last reply's `next`),
 * `undated`, `kind`.
 */
export const timeline_page = (query = {}) =>
	fetchE("/kurji/timeline", { query }).then((v) => v.json())

/**
 * The timeline's refresh nudge. It has no socket view to re-request, so
 * a `media` ping lands here instead: bump a counter and let a mounted
 * timeline re-ask for its first page. Coalesced exactly like the views —
 * lead with the first, fold the rest of a burst into one more.
 */
export const timeline_nudge$ = writable(0)

class MediaDB extends SocketDB {
	constructor() {
		// This store isn't only media's: chunk's editor pulls it in through
		// `AllSelectable.svelte`, so inside the Talebox shell it must go through
		// the bridge like every other socket. A real `WebSocket` there dials
		// Tauri's own origin and dies; the bridge answers a stream the core
		// doesn't carry with an honest refusal instead.
		super("/kurji/stream", make_socket)
		// `media/<id>` is only ever the box working on its own: the derive
		// task finishing a webp (`db/task/mod.rs`) and the probe reading a
		// file's metadata (`db/probe.rs`). Both still refresh whatever is on
		// screen — they just aren't news, and a thousand-photo ingest would
		// otherwise turn the corner gear once per photo. A person's change
		// pings `tree` or `ingest/*`, which stay news.
		this.quiet_resources = ["media/"]
	}
	/** The gallery's page is always requested with the active
	 * search/facet/sort; a membership view's page never is (see
	 * `view_page_query`), and the bare `views` list takes no query at all. */
	request_for(sub) {
		if (sub.resource.startsWith("views/all")) {
			return { resource: sub.resource, value: view_query() }
		}
		const paged = /^views\/([\w-]+)\/paged$/.exec(sub.resource)
		if (paged) {
			return { resource: sub.resource, value: view_page_query(paged[1]) }
		}
		return super.request_for(sub)
	}
	/**
	 * Request update for view subscribers with at least 1 listener.
	 *
	 * Coalesced, because every mutation the server sees broadcasts its own
	 * `media` ping and a batch sends one per item: twenty deletes answered one
	 * at a time is twenty whole-list swaps, each interrupting the last one's
	 * animation. Lead with the first (a single change should land instantly),
	 * then let the rest of the burst collapse into one more. The window is
	 * wider than the grid's transition so two can never overlap.
	 */
	maybe_request_views() {
		if (this.views_cooling) {
			this.views_pending = true
			return
		}
		Object.entries(this.subs).forEach(([k, v]) => {
			if (k.startsWith("views") && v.request_on && v.listening) {
				this.send(this.request_for(v))
			}
		})
		this.views_cooling = setTimeout(() => {
			this.views_cooling = undefined
			if (!this.views_pending) return
			this.views_pending = false
			this.maybe_request_views()
		}, VIEWS_COALESCE_MS)
	}
	/** Same cooling, wider window, for the room's snapshot: only a snap
	 * somebody pulled gets re-pulled — an island that never opened the
	 * room never pays for one. */
	maybe_refresh_snapshot() {
		if (this.snap_cooling) {
			this.snap_pending = true
			return
		}
		if (get(snap$)) pull_snapshot()
		this.snap_cooling = setTimeout(() => {
			this.snap_cooling = undefined
			if (!this.snap_pending) return
			this.snap_pending = false
			this.maybe_refresh_snapshot()
		}, SNAP_COALESCE_MS)
	}
	/** Same cooling as the views, for `timeline_nudge$` (see it above). */
	maybe_nudge_timeline() {
		if (this.timeline_cooling) {
			this.timeline_pending = true
			return
		}
		timeline_nudge$.update((n) => n + 1)
		this.timeline_cooling = setTimeout(() => {
			this.timeline_cooling = undefined
			if (!this.timeline_pending) return
			this.timeline_pending = false
			this.maybe_nudge_timeline()
		}, VIEWS_COALESCE_MS)
	}
	on_message(text) {
		let m = super.on_message(text)

		// Resource changes
		if (m.resource && typeof m.value === "undefined") {
			const eff = ping_effects(m.resource)
			if (eff.views) this.maybe_request_views()
			if (eff.timeline) this.maybe_nudge_timeline()
			if (eff.snapshot) this.maybe_refresh_snapshot()
			if (eff.record) this.maybe_request_update(eff.record)
		}

		return m
	}
}

export const db = new MediaDB()

function mediaDelete(id) {
	return fetchE(`/kurji/kurji/${id}`, { method: "DELETE" }).then((v) => v.json())
}



const query_to_uri = (query) =>
	typeof query === "object"
		? (Object.entries(query).length ? "?" : "") +
		Object.entries(query)
			.filter(([k, v]) => k && v)
			.map(([k, v]) => encodeURIComponent(k) + "=" + encodeURIComponent(v))
			.join("&")
		: query

export const query_from_uri = (query) =>
	typeof query === "string"
		? Object.fromEntries(
			query
				.replace(/^\?/, "")
				.split("&")
				.map((v) => {
					v = v.split("=")
					return [decodeURIComponent(v[0]), decodeURIComponent(v[1])]
				})
				.filter(([k, v]) => k && v)
		)
		: query

export const make_query = (query) => {
	query = query_from_uri(query ?? "")
	// console.log(query)
	// query = { ...base_query, ...query }
	return query_to_uri(query)
}

let notification_id

export const actions = {
	media: {
		...media,
		post_many: (...v) => media.post_many(...v).then(v => {db.maybe_request_views();db.maybe_nudge_timeline();return v}),
		patch: ({ id, ...v }) => {
			setStatus(fetchJson(`/kurji/kurji/${id}`, { method: "PATCH", body: v }), { on_resolve: "Changes saved!" }).then((v) =>
				v.json()
			)
		},
		/** The quiet promotion. "Curated" retired as a UI word with the
		 * tier (docs/kurji.md) — this puts a record on the counter
		 * (`Media::counted`), a custody fact, not a cost caste — so an act
		 * of curation (an album made, a link shared) warms what it touches
		 * and never says a word about it. `tier: "curated"` is the wire's
		 * own retained spelling of that fact for `PATCH /kurji/kurji/{id}`
		 * (`MediaPatch`); nothing outside this door ever sees the word.
		 * `quiet`: not even the chrome's save tick; the act that called
		 * this already reported itself. */
		warm_many: async (ids) => {
			for (const id of ids)
				await fetchJson(`/kurji/kurji/${id}`, {
					method: "PATCH",
					body: { tier: "curated" },
					quiet: true,
				}).catch(() => {})
			db.maybe_request_views()
		},
		/** What still points at one record (`GET /kurji/kurji/{id}/refs`):
		 * `[{service, id}, …]` — the lightbox's "Used by" line. */
		refs_of: (id) => fetchE(`/kurji/kurji/${id}/refs`).then((v) => v.json()),
		/** The batched ask (`POST /kurji/refs`) — the delete dialog's
		 * conscience: `{id: [{service, id}], …}`, claimed ids only. The door
		 * takes 512 ids per ask, so bigger batches go in slices. Quiet: a
		 * read that has to be a POST, like chunk's search. */
		refs_many: async (ids) => {
			const out = {}
			for (let i = 0; i < ids.length; i += 512)
				Object.assign(
					out,
					await fetchJson("/kurji/refs", {
						body: { ids: ids.slice(i, i + 512) },
						quiet: true,
					}).then((v) => v.json())
				)
			return out
		},
		/** Where a record's bytes sit in your machines' trees
		 * (`GET /kurji/kurji/{id}/spots`): `{spots: [{host, dirs, name, entry}]}`. */
		spots_of: (id) => fetchE(`/kurji/kurji/${id}/spots`).then((v) => v.json()),
		/** A note's name, for "Used by" and the delete ask — `null` when the
		 * note isn't yours to see (or the door isn't reachable from here). */
		note_title: (id) =>
			fetchE(`/chunk/chunks/${id}`)
				.then((v) => v.json())
				.then((v) => title_of(v.value))
				.catch(() => null),
		remove_many: (v_array) =>
			batch_upload(
				v_array,
				mediaDelete,
				({ result, done, left, failed = 0 }) => {
					let value = `Removed ${done} of ${done + left + failed}.`
					if (failed) value += ` ${failed} failed.`
					notification_id = notifications.add({
						id: notification_id,
						value,
						timeout: 0,
					})
				},
				(results, failed = []) => {
					notifications.add({
						id: notification_id,
						timeout: 10000,
						value: failed.length
							? `Removed ${results.length} item(s), ${failed.length} failed.`
							: `Removed ${results.length} items successfully!`,
					})
					notification_id = undefined
					db.maybe_request_views()
					db.maybe_nudge_timeline()
				}
			),
	},
}

/**
 * Filename search for the chrome's overlay (`@utils/search`, loaded through
 * `island.js`): `[{id, title}]`, newest first, one screenful.
 *
 * Media has no HTTP door for names — the search lives in the socket's paged
 * view, the one the grid watches with the facets on screen. So this asks the
 * same view once, by id, and *not* under the grid's resource: a reply lands
 * on whichever subscription shares its resource string (`@stores/socket`),
 * and `views/all/paged` is the grid's — the overlay's twenty hits would
 * replace the room behind it. The server ignores segments past `paged`
 * (`slepau/kurji/src/socket.rs`, `dispatch`), so the tail is a name the
 * grid never subscribes to.
 *
 * A one-off ask dials the socket if nothing on the page holds it — from
 * chunk, say. Nothing watches it afterwards, so it is let go the way a view's
 * last watcher lets it go: after the grace, not for the page's life.
 */
export const search = (text) =>
	db
		.send_promise({
			resource: "views/all/paged/search",
			value: JSON.stringify({ search: text, limit: 20 }),
		})
		.then(([answer]) =>
			(Array.isArray(answer?.data) ? answer.data : []).map((m) => ({
				id: m.id,
				title: m.name,
			}))
		)
