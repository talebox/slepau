/**
 * Marking read: the scene (`docs/tavla.md` §5), and the two things it needs —
 * whether the page is in front, and a debounced write of **the newest node
 * drawn** ([`read_node`]: the tail's own page while the log is at the tail, the
 * window's slice while one stands — and nothing at all while a reader is parked
 * in history). Pure and clock-free, so `read.test.js` holds it without a browser
 * (the timers are handed in).
 *
 * The stance it keeps: **a read you did not do is worse than a dot you did not
 * clear.** The watermark only moves while the conversation is mounted and the
 * window is visible and focused, debounced about a second, on open, on each
 * new view while in front, and on the way out. Hidden, backgrounded or another
 * island in front: nothing is marked. The dot itself is the box's (`unread` on
 * the sidebar's rows); this side only ever *clears* it, by saying **which node
 * it drew** — [`read_node`]'s answer, never the box's own `head`.
 */

/** How long a mark waits: the same beat §5 names (~1 s), so a turn's pings
 *  (~4/s) cost one write, and leaving a room costs one more. */
export const MARK_DELAY = 1000

/**
 * **The node a view marks read**: the newest node **drawn**, and only where the
 * window holds the tail.
 *
 * The box's newest node and this device's are two different things once the log
 * windows the read: `transcript.head` is the newest node the *conversation* has
 * (`slepau/tavla/src/conversation/view.rs::Transcript`), while a reader parked in
 * old history drew none of the newest messages — so marking the head there would
 * clear a dot for words nobody saw, the one failure §5 rules worse than a dot
 * left standing. What answers is the drawn list's own last node.
 *
 * Three cases, one rule:
 *
 *   - the window **holds the tail** (`edges.has_after === false`: no window, or a
 *     window whose slice reaches the newest messages) → the newest node drawn,
 *     which at the tail *is* the newest node — today's behaviour as this rule's
 *     special case, never a second rule beside it;
 *   - a window that **does not hold the tail** (older history, a jump's page) →
 *     **nothing**: the watermark must not move at all
 *     (`slepau/tavla/src/conversation/spine.rs::mark_seen` refuses to move it
 *     backwards anyway, and a device that tried would be telling a lie);
 *   - nothing drawn at all (an empty chat, a boot with no view), or edges nobody
 *     can read → nothing.
 *
 * **The turn in flight is not a node.** The pending answer rides the drawn list
 * under a placeholder key the box re-mints when the save lands
 * (`turns.rs` — the settled key is a different string), so a row marked `pending`
 * is skipped and what is named is the newest **persisted** node drawn: the
 * question the turn is answering. A ghost and an owed message carry no node at
 * all and are skipped by the same reading.
 *
 * Pure: the drawn list and the edges the store already publishes, nothing else.
 */
export function read_node(drawn, edges) {
	if (edges?.has_after !== false) return null
	for (let i = (drawn?.length ?? 0) - 1; i >= 0; i--) {
		const msg = drawn[i]
		if (msg?.node && !msg.pending && !msg.ghost) return msg.node
	}
	return null
}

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
 *
 * **What a mark is a mark of is [`read_node`]'s rule**, not this scene's: the
 * caller says the newest node it drew, and the scene only decides *when* to say
 * it.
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
