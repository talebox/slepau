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

/** The query key a room rides under. */
export const ROOM_KEY = "c"

/**
 * A conversation id's shape — two proquints, `babab_dabab`
 * (`slepau/tavla/src/socket.rs::valid_id`). A query string is the one place
 * this app gets an id from outside, and a malformed one is nobody's room: the
 * store would subscribe to a resource no box has and sit on an empty chat.
 */
const ROOM = /^[bdfghjklmnprstvz][aiou][bdfghjklmnprstvz][aiou][bdfghjklmnprstvz]_[bdfghjklmnprstvz][aiou][bdfghjklmnprstvz][aiou][bdfghjklmnprstvz]$/

/** The room a query string names, or null — `"?c=babab_dabab"`, `"?"`, `""`. */
export function room_in(search = "") {
	let value
	try {
		value = new URLSearchParams(search).get(ROOM_KEY)
	} catch {
		return null
	}
	return value && ROOM.test(value) ? value : null
}

/**
 * `path` showing `id` — the URL to leave in the address bar. No room is the
 * path alone: a draft is not a place, and nothing is invented for it.
 */
export function room_href(path = "", id = null) {
	return id ? `${path}?${ROOM_KEY}=${id}` : path
}
