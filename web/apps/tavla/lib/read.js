/**
 * Marking read: the scene (`docs/tavla.md` §5), and the two things it needs —
 * whether the page is in front, and a debounced write of the node that was
 * rendered. Pure and clock-free, so `read.test.js` holds it without a browser
 * (the timers are handed in).
 *
 * The stance it keeps: **a read you did not do is worse than a dot you did not
 * clear.** The watermark only moves while the conversation is mounted and the
 * window is visible and focused, debounced about a second, on open, on each
 * new view while in front, and on the way out. Hidden, backgrounded or another
 * island in front: nothing is marked. The dot itself is the box's (`unread` on
 * the sidebar's rows); this side only ever *clears* it, by saying what it
 * rendered.
 */

/** How long a mark waits: the same beat §5 names (~1 s), so a turn's pings
 *  (~4/s) cost one write, and leaving a room costs one more. */
export const MARK_DELAY = 1000

/**
 * Is the page in front of the person? The app's own notion, in the browser's
 * spelling: the window is visible and focused — the web half of the Tauri
 * shell's `notify::in_front` (`is_visible() && is_focused()`). Read at the
 * moment it is asked, never latched from an event.
 */
export function in_front(doc = globalThis.document) {
	if (!doc || doc.hidden) return false
	return typeof doc.hasFocus !== "function" || doc.hasFocus()
}

/**
 * The debounced watermark (`docs/tavla.md` §5). `post(conversation, node)` is
 * the one way out — store.js sends it to the `/seen` door, a test passes a
 * fake box. `set`/`clear` are `setTimeout`/`clearTimeout`, so a test can wind
 * the clock by hand.
 *
 * The newest node per conversation wins (a whole transcript renders between
 * two writes, and only the head of what was rendered matters), a node already
 * written is not written again, and a failed write keeps its mark: the next
 * node, or the way-out flush, tries again. A dot that stays is the honest
 * direction of that failure.
 */
export function create_marks({
	post,
	delay = MARK_DELAY,
	set = (fn, ms) => setTimeout(fn, ms),
	clear = (t) => clearTimeout(t),
} = {}) {
	/** conversation → the newest node rendered but not yet written. */
	let held = new Map()
	/** conversation → the newest node the box has taken, so a ping that moved
	 *  nothing costs nothing. A failed write is not one. */
	const taken = new Map()
	let timer = null

	function write() {
		timer = null
		const batch = [...held]
		held = new Map()
		for (const [id, node] of batch) {
			Promise.resolve()
				.then(() => post(id, node))
				.then(() => {
					if (!held.has(id)) taken.set(id, node)
				})
				.catch(() => {
					// Nothing newer was marked in the meantime: keep it, so a
					// later view (or the way out) tries again.
					if (!held.has(id)) held.set(id, node)
				})
		}
	}

	/** This device rendered up to `node` in `conversation`. */
	function mark(id, node) {
		if (!id || !node) return
		if (held.get(id) === node || taken.get(id) === node) return
		held.set(id, node)
		if (timer) clear(timer)
		timer = set(write, delay)
	}

	/** The way out: write now, everything still owed — the id is the guard, so
	 *  a flush for a conversation with nothing pending writes nothing at all
	 *  (and a switch that owes two of them writes both: each was rendered). */
	function flush(id) {
		if (id && !held.has(id)) return
		if (timer) clear(timer)
		write()
	}

	/** What is waiting, for a caller that wants to know (tests, mostly). */
	const pending = () => new Map(held)

	return { mark, flush, pending }
}
