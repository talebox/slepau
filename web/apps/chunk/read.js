/**
 * **Marking the notes read** (`docs/notes.md`, "What is new for me"): the two
 * things a client half needs — whether the notes are actually in front of the
 * member, and a debounced write of **the newest note drawn** ([`read_place`]).
 *
 * The stance is tavla's, word for word (`apps/tavla/lib/read.js`): **a read you
 * did not do is worse than a dot you did not clear.** The watermark only moves
 * while a page that draws notes is mounted and the window is visible and
 * focused, debounced about a second, on open and on every new row drawn while
 * in front, and on the way out. Hidden, backgrounded or another island in
 * front: nothing is marked. The place itself is the box's (`views/mark`); this
 * side only ever *raises* it, by saying which note it drew.
 *
 * Chunk's place is one number, not one per room, so the scene is simpler than
 * tavla's: the highest place drawn wins, and the one way out is a single
 * `POST /chunk/mark` (`store.js::marks`).
 */

/** How long a mark waits: the same beat tavla names (~1 s), so a scroll that
 *  draws a pageful of notes costs one write, and leaving costs one more. */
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
 * **The place a drawn list marks**: the newest `modified` among the notes the
 * member was shown, or `null` for nothing drawn.
 *
 * The pages that draw notes hand this the rows they drew: the flat listing its
 * drawn slice (`pages/Notes.svelte`'s `chunks_slice`), the well its one level
 * of `views/well/{id}` children (`pages/Well.svelte`'s `drawn`), the editor the
 * note open in front (`pages/Edit.svelte`'s `view`), so the newest row drawn is
 * the newest second the member has seen — the high-water place the box's own
 * `since` calls `place`. Nothing drawn (an empty well, a boot with no view) is
 * nothing to name. A row with no readable `modified` is skipped: a place
 * nobody can read is not a place this device may write.
 *
 * **Never a place the member was not shown.** This is the newest note *drawn*,
 * never the box's newest or a second invented to round past it — writing a
 * place ahead of what was shown would hide a note by claiming to have read it,
 * the one failure `docs/notes.md` rules worse than a note shown twice.
 */
export function read_place(rows) {
	let newest = null
	for (const row of Array.isArray(rows) ? rows : []) {
		const m = Number(row?.modified)
		if (Number.isFinite(m) && (newest === null || m > newest)) newest = m
	}
	return newest
}

/**
 * The debounced watermark (`docs/notes.md`). `post(place)` is the one way out —
 * `store.js` sends it to `/chunk/mark`, a test passes a fake box. `set`/`clear`
 * are `setTimeout`/`clearTimeout`, so a test can wind the clock by hand.
 *
 * The **highest** place wins (a whole page of notes renders between two writes,
 * and only the newest second in it matters), a place already written is not
 * written again, and a failed write keeps its mark: the next row, or the
 * way-out flush, tries again. A gear that stays bold is the honest direction of
 * that failure.
 *
 * Monotone, like the box's own `Marks::raise`: a place at or before the one
 * held is a no-op here as there, so a list that shrinks (a note deleted
 * underneath the member) can never pull the mark backwards.
 */
export function create_marks({
	post,
	delay = MARK_DELAY,
	set = (fn, ms) => setTimeout(fn, ms),
	clear = (t) => clearTimeout(t),
} = {}) {
	/** The highest place drawn but not yet written. */
	let held = null
	/** The highest place the box has taken, so a draw that moved nothing costs
	 *  nothing. A failed write is not one. */
	let taken = null
	let timer = null

	function write() {
		timer = null
		const place = held
		held = null
		if (place === null) return
		Promise.resolve()
			.then(() => post(place))
			.then(() => {
				if (held === null || held <= place) taken = place
			})
			.catch(() => {
				// Nothing newer was marked in the meantime: keep it, so a later
				// draw (or the way out) tries again.
				if (held === null || held < place) held = place
			})
	}

	/** This device drew notes up to `place`. */
	function mark(place) {
		if (!Number.isFinite(place)) return
		if (held !== null && place <= held) return
		if (taken !== null && place <= taken) return
		held = place
		if (timer) clear(timer)
		timer = set(write, delay)
	}

	/** The way out: write now, if anything is owed. Nothing owed writes
	 *  nothing at all. */
	function flush() {
		if (held === null) return
		if (timer) clear(timer)
		write()
	}

	/** What is waiting, for a caller that wants to know (tests, mostly). */
	const pending = () => held

	return { mark, flush, pending }
}
