/**
 * The box's search rows → the overlay's, pure so `rows.test.js` holds it
 * without a socket (`search.js` reaches for the store).
 *
 * The box answers a search with `{id, title, snippet, at}`
 * (`slepau/tavla/src/conversation/view.rs::Hit`): the chat's id, the title
 * the box wrote for it, and — when the match was in a message — a one-line
 * excerpt framed around it, and when that message was said. The overlay's row
 * is `{id, title, where, when}`: the `snippet` is the where, the `at` is the
 * when (`lib/time.js::stamp`, the same date a drawer row carries), and a
 * title-only hit carries no where because the title is the where then. Nothing
 * here reads a message or re-cuts the query (`docs/notes.md`): the box that
 * read the text already said where.
 *
 * **The box does not say *which message* matched** — `Hit` carries the
 * conversation, its title, the excerpt and the instant, and no node key — so a
 * row lands on the chat, not on the message. Its `?c=&n=` leg is already read
 * (`lib/link.js::node_in`, `lib/landing.js`), so the day the box adds the key
 * the landing is one field, not a second router.
 */
import { stamp } from "./time.js"

/** `[{id, title, snippet, at}]` → `[{id, title, where, when}]`, in the box's own
 * (best-first) order. Anything that is not a list answers nothing. */
export const rows_from = (hits) =>
	(Array.isArray(hits) ? hits : []).map((h) => ({
		id: h.id,
		title: h.title,
		where: h.snippet,
		// A hit with no instant (title-only answers are dated by the chat's own
		// last word, so in practice there is one) draws no stamp at all.
		when: h.at > 0 ? stamp(h.at) : "",
	}))
