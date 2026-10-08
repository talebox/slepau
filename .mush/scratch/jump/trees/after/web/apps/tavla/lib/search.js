/**
 * The drawer's search, minus the pixels: what a query is, when an answer
 * still counts, where the cursor may stand, and where the match sits in a
 * row. Pure, so `search.test.js` holds it without a browser.
 *
 * The box does the finding (`slepau/tavla/src/socket.rs`, the `search` ask —
 * `docs/tavla.md` §3): a case-folded substring over the member's own
 * conversations, answering `[{id, title, snippet, at}]`. What is left on this
 * side is picking the match back out of a title or an excerpt so a row can
 * show it, and the three rules the chrome's own overlay already keeps
 * (`@utils/search`): trim the query, newest answer wins, never wrap the
 * cursor.
 */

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

/**
 * A string as search compares it: lowercased character by character.
 *
 * Doing the fold ourselves — one character at a time — is what lets a match be
 * cut back out of the original: a character's lowercase can be longer than the
 * character (`İ` folds to two of them), so a byte offset into the fold is not
 * one into the text. Rust's `view::find_fold` folds the same way on the box,
 * so a match it found is a match here.
 */
const fold = (s) => [...String(s ?? "")].map((c) => c.toLowerCase()).join("")

/**
 * Where `q` sits in `text`, case folded: `{ start, end }` in `text`'s own
 * indices, or `null`. An empty query is nothing to find.
 */
export function find(text, q) {
	const t = String(text ?? "")
	const needle = fold(q)
	if (!needle || !t) return null
	const at = fold(t).indexOf(needle)
	if (at === -1) return null
	const ends = at + needle.length
	// Walk the text and its fold together, one character at a time, so the
	// folded span lands back on what a person reads.
	let folded = 0
	let start = null
	let i = 0
	for (const c of t) {
		if (folded >= ends) return { start, end: i }
		if (start === null && folded >= at) start = i
		folded += fold(c).length
		i += c.length
	}
	return start === null ? null : { start, end: t.length }
}

/**
 * A row's text, cut into the three pieces a renderer needs: what came before
 * the match, the match itself, and what follows. No match — a title that does
 * not hold the query, an excerpt the box framed around it but the query has
 * been typed past — is one piece, shown whole.
 */
export function split(text, q) {
	const t = String(text ?? "")
	const at = find(t, q)
	if (!at) return { before: t, hit: "", after: "" }
	return {
		before: t.slice(0, at.start),
		hit: t.slice(at.start, at.end),
		after: t.slice(at.end),
	}
}
