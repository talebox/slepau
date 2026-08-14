import { SocketDB } from "../../common/stores/socket"
import { make_socket } from "../../common/stores/bridge"
import { fetchE } from "@utils/network"
import { writable, get } from "svelte/store"
import notifications from "../../common/stores/notifications"
import { batch_upload, login } from "../../common/utils/utils"
import { fetchJson } from "../../common/utils/network"
import media from "../../common/stores/media"
import { setStatus } from "../../common/stores/status"

export const editing_id$ = writable()
export const search$ = writable("")
/** Kind facet ("" = all): image | video | audio | document | other */
export const kind$ = writable("")
/** "created" (newest first) or "size" (biggest first — take stock) */
export const sort$ = writable("created")
/** The ids the counter currently shows, in order — what the lightbox
 * walks with ←/→ so you never have to go back to the grid to move on. */
export const view_list$ = writable([])

/** One comfortable screenful — the paging unit. */
export const PAGE = 48

/** How long a burst of `media` pings folds into one view request. Must stay
 * above the grid's swap animation (300ms) so two never run at once. */
const VIEWS_COALESCE_MS = 400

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
	return JSON.stringify({
		...(search ? { search } : {}),
		...(kind ? { kind } : {}),
		...(sort !== "created" ? { sort } : {}),
		limit,
		...extra,
	})
}

class MediaDB extends SocketDB {
	constructor() {
		// This store isn't only media's: chunk's editor pulls it in through
		// `AllSelectable.svelte`, so inside the Talebox shell it must go through
		// the bridge like every other socket. A real `WebSocket` there dials
		// Tauri's own origin and dies; the bridge answers a stream the core
		// doesn't carry with an honest refusal instead.
		super("/media/stream", make_socket)
	}
	/** Views are always requested with the active search/facet/sort */
	request_for(sub) {
		if (sub.resource.startsWith("views")) {
			return {
				resource: sub.resource,
				value: view_query(),
			}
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
	on_close() {
		super.on_close()
		// A stream that never opened is usually an expired session;
		// confirm with a probe and go to login, like index.js does
		if (!this.ever_opened) {
			fetch("/auth/user")
				.then((r) => (r.ok ? r.json() : Promise.reject()))
				.then((claims) => {
					if (!claims.user || claims.user === "public") login()
				})
				.catch(() => {})
		}
	}
	on_message(text) {
		let m = super.on_message(text)

		// Resource changes
		if (m.resource && typeof m.value === "undefined") {
			if (m.resource === "media") {
				this.maybe_request_views()
			} else if (m.resource.startsWith("media")) {
				this.maybe_request_update(m.resource)
			}
		}

		return m
	}
}

export const db = new MediaDB()

function mediaDelete(id) {
	return fetchE(`/media/media/${id}`, { method: "DELETE" }).then((v) => v.json())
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
		post_many: (...v) => media.post_many(...v).then(v => {db.maybe_request_views();return v}),
		patch: ({ id, ...v }) => {
			setStatus(fetchJson(`/media/media/${id}`, { method: "PATCH", body: v }), { on_resolve: "Changes saved!" }).then((v) =>
				v.json()
			)
		},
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
				}
			),
	},
}
