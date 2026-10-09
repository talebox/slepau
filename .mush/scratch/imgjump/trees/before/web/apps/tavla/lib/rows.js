/**
 * The box's search rows → the overlay's, pure so `rows.test.js` holds it
 * without a socket (`search.js` reaches for the store).
 *
 * The box answers a search with `{id, title, snippet, at}`
 * (`slepau/tavla/src/conversation/view.rs::Hit`): the chat's id, the title
 * the box wrote for it, and — when the match was in a message — a one-line
 * excerpt framed around it. The overlay's row is `{id, title, where}`: the
 * `snippet` is the where, and a title-only hit carries none because the
 * title is the where then. Nothing here reads a message or re-cuts the
 * query (`docs/notes.md`): the box that read the text already said where.
 */

/** `[{id, title, snippet, at}]` → `[{id, title, where}]`, in the box's own
 * (best-first) order. Anything that is not a list answers nothing. */
export const rows_from = (hits) =>
	(Array.isArray(hits) ? hits : []).map((h) => ({
		id: h.id,
		title: h.title,
		where: h.snippet,
	}))
