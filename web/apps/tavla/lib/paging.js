/**
 * **The seam's rules** — where the reader stands in the drawn page, and whether
 * the page must grow.
 *
 * The log draws a **page**, not the conversation (`lib/messages.js::drawn_of`,
 * `docs/tavla.md` §3): a bounded slice of the read around one key. So a reader
 * who keeps scrolling always reaches an edge of what is drawn, and the two
 * things this file decides are **when to grow the page** and **which key to
 * grow it around**. Neither is a press: the page grows as the reader comes
 * within a screen of an edge, both ways, and the reader never asks
 * (`Log.svelte::fill`). **One screen ahead** ([`SEAM`]): a page of the box's own
 * screenful is answered from the device's copy or from a local read in one
 * breath, so a screen of lead is enough — a second page further would be
 * fetching history nobody has come near.
 *
 * **The device's copy is the first tier** ([`cached`]). `lib/messages.js` keeps
 * every message it has seen and the stretches of order the box vouched for, so
 * the rows just past the edge of a page the reader has already walked are
 * usually *already here*: growing the page onto them asks the box for nothing,
 * which is what makes a second walk over the same history instant. Only when the
 * copy's own run ends at the edge ([`cached`] false) does the store ask the box
 * (`store/views.js::grow_window`, which makes exactly that call).
 *
 * **And the reader's own movement is the governor.** A page that grew without
 * the reader moving must not grow again — a short page in a tall pane would
 * otherwise walk the whole history in one sitting. [`MOVE`] is how far the reader
 * must have moved since the last growth on a side before that side may grow
 * again, so a fill is one page per gesture and the seam is always the reader's to
 * approach. The one exception is a page still **shorter than the pane**: there is
 * nowhere to move, so it keeps filling until the log overflows (and the rule's own
 * geometry then governs it) — a chat smaller than its window opens whole, which
 * is what "show me everything" means at that size.
 *
 * **A growth holds, it never jumps** — and the walk down is the direction with
 * the harder arithmetic. A down growth re-centres the page on its last key, which
 * folds away content *above* the row the eye is on and adds a page below it; the
 * log puts that row back through the fold's own heights
 * (`lib/autoscroll.js::hold_place`/`park_shift` — measured boxes, never a guess),
 * so the reader's place is the seam's key at both ends. What this rule cannot do
 * is invent the tail: a walk down arrives only because the log's transcript is
 * the newest page and never a page it read on the way
 * (`store/views.js::on_view`, `lib/messages.js::holds_tail`) — `close_window` is
 * the log's trust in exactly that, and `paging.test.js`'s walk down holds it.
 *
 * Pure — no DOM and no store: `Log.svelte` measures the scroller and hands the
 * numbers in; `paging.test.js` holds these rules bare.
 */
import { PAGE, around } from "./messages.js"

/** How many screens ahead of an edge the page grows: one — the reader should
 *  never see the edge, and a page is cheap enough to fetch from a screen away. */
export const SEAM = 1

/** How far the reader must move (as a fraction of a screen) since a side last
 *  grew before that side may grow again. One page per gesture, so a log that
 *  overflows never walks its history by itself — only one still shorter than its
 *  pane does (above), where there is no gesture to wait for. */
export const MOVE = 0.25

/**
 * **Which edge is due, and the key to grow around** — null when the reader is
 * not near an edge, when nothing lies beyond it, or when that side grew without
 * the reader moving since.
 *
 * `keys` is the drawn page's own keys in the box's order (a live-edge row with
 * no node is not one: `key_of` cannot name it and the box would answer a
 * sentence for it), `scroll`/`height`/`content` are the scroller's own three
 * numbers (`scrollTop`, `clientHeight`, `scrollHeight`), `more` is what
 * `store/views.js::edges` says about the two edges, and `filled` is where the
 * reader stood when each side last grew (`{up: scrollTop, down: scrollTop}`).
 *
 * The **nearer** edge is answered first: a page that fits the pane is within a
 * screen of both, and the one the reader is closer to is the one they are
 * heading for. The key is the row at that edge — the page grows *around* it, so
 * the row under the reader's eye is what the box centres on and the log can put
 * it back where it stood (`lib/autoscroll.js::hold_place`).
 */
export function seam({ keys, scroll, height, content, more, filled }, { seam = SEAM, move = MOVE } = {}) {
	const first = keys?.[0]
	const last = keys?.[keys.length - 1]
	if (!first || !last || !(height > 0)) return null
	const gap = { up: scroll, down: content - scroll - height }
	const sides = gap.up <= gap.down ? ["up", "down"] : ["down", "up"]
	for (const side of sides) {
		if (!more?.[side]) continue
		if (gap[side] > height * seam) continue
		// A page shorter than the pane has no scroll to move with: it keeps filling
		// until the log overflows, and the reader governs it from there.
		const was = filled?.[side]
		if (was != null && content > height && Math.abs(scroll - was) < height * move) continue
		return { side, key: side === "up" ? first : last, gap: gap[side] }
	}
	return null
}

/**
 * **Does the device's copy already hold the row past the edge?** — true when
 * growing the page around `key` would move it onto rows this device already
 * holds, so `store/views.js::grow_window` can slide the page without asking the
 * box. `side` is `"up"` (the row above the page's first key) or `"down"` (the
 * row below its last).
 *
 * The test is the window the copy would draw: `lib/messages.js::around` centred
 * on `key` — if the slice's own edge is not `key`, the copy's run continues past
 * it and the page has somewhere to go. A copy that holds the key but ends its run
 * there answers false: the box is the only one who knows what is above (or below)
 * that, and it is asked.
 */
export function cached(copy, key, side, limit = PAGE) {
	const win = around(copy, key, limit)
	if (!win) return false
	return side === "up" ? win.keys[0] !== key : win.keys[win.keys.length - 1] !== key
}
