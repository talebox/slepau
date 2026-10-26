/**
 * The drawer's search, minus the pixels: what a query is, when an answer
 * still counts, where the cursor may stand, and where the match sits in a
 * row. Pure, so `search.test.js` holds it without a browser.
 *
 * The box does the finding (`slepau/tavla/src/socket.rs`, the `search` ask —
 * `docs/tavla.md` §3): the household's one matching rule over the member's
 * own conversations (`common/src/search.rs` — words, every word a
 * word-prefix, case folded), answering `[{id, title, snippet, at}]`. What is
 * left on this side is picking the match back out of a title or an excerpt
 * so a row can show it — the first word the box matched
 * (`@utils/match::words`) — and the three rules the chrome's own overlay
 * already keeps (`@utils/search`): trim the query, newest answer wins, never
 * wrap the cursor.
 *
 * **Where the match sits is not this island's rule**: `find`/`split` live in
 * `@utils/match` beside `words`/`holds`, and this file re-exports them, so the
 * drawer's chips and the chrome's overlay cut a row the same way
 * (`apps/tavla/Sidebar.svelte`, `common/comps/Search.svelte`).
 */
export { find, split } from "../../../common/utils/match.js"

/** The query as the box should hear it. Whitespace is nothing to look for, so
 *  an empty one is not asked at all. */
export const clean = (q) => String(q ?? "").trim()

/** A query in the box means results: the list is the answers now. */
export const has_query = (q) => clean(q) !== ""

/** The answer on screen is the answer to *this* query — so an empty list is
 *  "nothing matches" and not "not back yet". */
export const is_answered = (q, asked) => has_query(q) && asked === clean(q)

/**
 * What a keystroke asks of the search, as one word: `"clear"`, `"up"`,
 * `"down"`, `"open"` — or `null`, the input's own. The drawer's keymap, minus
 * the pixels (`Sidebar.svelte` calls it and moves the cursor).
 *
 * The dead half is gone with it: a cursor that only `step` moves never leaves
 * the list, so `Enter` always stands on a hit — `hits[cursor] ?? hits[0]` was
 * answering a state that cannot exist.
 */
export function search_key(key, hits = [], cursor = 0) {
	if (key === "Escape") return "clear"
	if (!hits.length) return null
	if (key === "ArrowDown") return "down"
	if (key === "ArrowUp") return "up"
	if (key === "Enter") return "open"
	return null
}

/**
 * "Only the newest ask counts." Every ask takes a ticket; when its answer
 * lands, `current(t)` says whether anyone still wants it — a slow answer for a
 * query you have already typed past is dropped, not painted over the fresh
 * one. Taking a ticket on every keystroke is what makes a slower earlier
 * answer lose to a faster later one.
 */
export function latest() {
	let n = 0
	return {
		take: () => ++n,
		current: (t) => t === n,
	}
}

/** Move the cursor `d` rows. It never leaves the list: no wrap, and `-1` only
 *  when there is nothing to stand on. */
export const step = (i, n, d) => (n ? Math.min(n - 1, Math.max(0, i + d)) : -1)
