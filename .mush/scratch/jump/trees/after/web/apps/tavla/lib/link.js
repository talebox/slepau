/**
 * A room in the address bar (`docs/tavla.md` §6): the one link shape this app
 * has.
 *
 * A notice's click is an ordinary link — `/app/tavla?c=babab_dabab` — because
 * that is the only thing the shell's `talebox://open` path can carry: the
 * bridge clicks an `<a href>`, the delegator navigates, and the island reads
 * the query. So the room a notice names is a *link*, and middle-click,
 * "copy link address" and a reload all work the way a link should.
 *
 * The address bar then stays honest: every switch writes the room on screen
 * back into it (store.js), so what is in the URL is what is in front of you.
 *
 * Pure and DOM-free (`link.test.js`): the caller hands in the strings.
 */
import { is_id } from "./ids.js"

/** The query key a room rides under. */
export const ROOM_KEY = "c"

/** The room a query string names, or null — `"?c=babab_dabab"`, `"?"`, `""`. */
export function room_in(search = "") {
	let value
	try {
		value = new URLSearchParams(search).get(ROOM_KEY)
	} catch {
		return null
	}
	return value && is_id(value) ? value : null
}

/**
 * `path` showing `id` — the URL to leave in the address bar. No room is the
 * path alone: a draft is not a place, and nothing is invented for it.
 */
export function room_href(path = "", id = null) {
	return id ? `${path}?${ROOM_KEY}=${id}` : path
}

/**
 * Is `pathname` this app's own page? `base` is `app_base("tavla")`
 * (`web/common/utils/base.js`) — the one answer to where tavla lives, asked
 * here rather than re-derived. The same shape the shell routes by: the page
 * itself, or something below it.
 */
export function ours(pathname = "", base = "") {
	return !!base && (pathname === base || pathname.startsWith(`${base}/`))
}

/**
 * **Where a room may be written**, and the only place that says so: `pathname`
 * wearing `id` when the bar is tavla's own page, `null` anywhere else. The
 * *rule*, not the bar, decides where `?c=` may land
 * (`store/views.js::keep_room`).
 *
 * The island does not own this question, because the island is not what
 * outlives the room: the shell destroys the Svelte root when it swaps islands
 * (`apps/talebox/shell.js`) and never the module graph, so a room that moved
 * while another island was on screen stamped tavla's `?c=` onto that island's
 * page — `/app/chunk/well/?c=hotom_zodan`. Off tavla's page there is no
 * write at all, and the bar is left exactly as it was found.
 */
export function room_path(pathname = "", id = null, base = "") {
	return ours(pathname, base) ? room_href(pathname, id) : null
}
