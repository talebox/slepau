/**
 * **Marking a note read** (`docs/notes.md`, "What is new for me"): the two
 * things a client half needs — whether the note is actually in front of the
 * member, and a debounced write of **the note open in front** ([`create_marks`]).
 *
 * The stance is tavla's, word for word (`apps/tavla/lib/read.js`): **a read you
 * did not do is worse than a gear you did not clear.** The mark only moves
 * while the note is open in front (`pages/Edit.svelte`), the window visible and
 * focused, debounced about a second, and on the way out. Hidden, backgrounded
 * or another island in front: nothing is marked. The mark itself is the box's
 * (`views/mark`); this side only ever *says which note it opened*.
 *
 * Chunk's mark is per note, where tavla's is per room: the editor is the note
 * open in front, and the write names it — `{chunk, modified}` to
 * `POST /chunk/read` (`store.js::marks`). **Listing is not reading**: a parent
 * that draws its children marks none of them, so opening it no longer raises
 * the mark past every child.
 */

/** How long a mark waits: the same beat tavla names (~1 s), so a fast switch
 *  between notes costs one write each, and leaving costs one more. */
export const MARK_DELAY = 1000

/**
 * Is the page in front of the person? The app's own notion, in the browser's
 * spelling: the window is visible and focused — the web half of the Tauri
 * shell's `notify::in_front` (`is_visible() && is_focused()`), and the same
 * reading tavla's `lib/read.js::in_front` takes. Read at the moment it is
 * asked, never latched from an event.
 */
export function in_front(doc = globalThis.document) {
	if (!doc || doc.hidden) return false
	return typeof doc.hasFocus !== "function" || doc.hasFocus()
}

/**
 * The debounced mark (`docs/notes.md`). `post({chunk, modified})` is the one
 * way out — `store.js` sends it to `/chunk/read`, a test passes a fake box.
 * `set`/`clear` are `setTimeout`/`clearTimeout`, so a test can wind the clock
 * by hand.
 *
 * **The note open in front wins**: the newest `modified` this device opened
 * for a note is what is written (an editor re-renders between two writes, and
 * only the note on screen matters), a read already taken is not written again,
 * and a failed write keeps its mark: the next open, or the way-out flush, tries
 * again. A mark that stays is the honest direction of that failure.
 *
 * Monotone per note, like the box's own read: a `modified` at or before the one
 * held or taken for that note is a no-op, so a view that lags can never pull
 * the mark backwards.
 */
export function create_marks({
	post,
	delay = MARK_DELAY,
	set = (fn, ms) => setTimeout(fn, ms),
	clear = (t) => clearTimeout(t),
} = {}) {
	/** note id → the newest `modified` opened but not yet written. */
	let held = new Map()
	/** note id → the newest `modified` the box has taken, so a re-render that
	 *  moved nothing costs nothing. A failed write is not one. */
	const taken = new Map()
	let timer = null

	function write() {
		timer = null
		const batch = [...held]
		held = new Map()
		for (const [chunk, modified] of batch) {
			Promise.resolve()
				.then(() => post({ chunk, modified }))
				.then(() => {
					if (!held.has(chunk)) taken.set(chunk, modified)
				})
				.catch(() => {
					// Nothing newer was marked in the meantime: keep it, so a
					// later open (or the way out) tries again.
					if (!held.has(chunk)) held.set(chunk, modified)
				})
		}
	}

	/** This device opened `chunk` at `modified`, in front. */
	function mark({ chunk, modified } = {}) {
		const at = Number(modified)
		if (!chunk || !Number.isFinite(at)) return
		const owed = held.get(chunk)
		if (owed !== undefined && owed >= at) return
		const took = taken.get(chunk)
		if (took !== undefined && took >= at) return
		held.set(chunk, at)
		if (timer) clear(timer)
		timer = set(write, delay)
	}

	/** The way out: write now, everything still owed. Nothing owed writes
	 *  nothing at all. */
	function flush() {
		if (!held.size) return
		if (timer) clear(timer)
		write()
	}

	/** What is waiting, for a caller that wants to know (tests, mostly). */
	const pending = () => new Map(held)

	return { mark, flush, pending }
}
