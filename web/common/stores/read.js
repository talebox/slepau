/**
 * **Reading, once.** A read mark is a record's place in this device's eye:
 * mark it read when the page is actually in front, debounced, with held and
 * taken memory, and a retry when the post does not land. Chunk's note read
 * (`apps/chunk/read.js`) and tavla's conversation read (`apps/tavla/lib/read.js`)
 * were that machine written twice with the nouns swapped — two answers to "in
 * front", two retry rules, unread counts one surface could contradict — so the
 * machine lives here and each app keeps only its words.
 *
 * What an app still owns: the key it marks (a note id, a conversation id), its
 * **verdict** on a value it already holds or has taken (`advances`: chunk's
 * `modified` only moves forward, tavla's node is an identity and a re-drawn
 * older node is still what was rendered), the `post` that names the box's own
 * door, and the call site that knows when a record is open in front.
 */

/** How long a mark waits: the same beat both apps name (~1 s), so a fast
 *  switch between records costs one write each, and leaving costs one more. */
export const MARK_DELAY = 1000

/**
 * Is the page in front of the person?
 *
 * The shell answers this in two native spellings, and **they are the
 * authoritative ones**: `notify::in_front` (`app/src-tauri/src/notify.rs:1523`)
 * asks the desktop's `main` window `is_visible() && is_focused()` — the same
 * predicate `notify::say` hushes a bubble on (`notify.rs:1561`) — while the
 * phone, which has no window to ask, takes the bridge's
 * `MainActivity.inFront()` (`app/src-tauri/gen/android/app/src/main/java/dev/talebox/app/MainActivity.kt:202`):
 * the `visible` flag `onResume`/`onPause` flip (`MainActivity.kt:83`, `:93`),
 * read at the ring (`Doorbell.kt:124`) and carried into the wake's budget
 * (`wake.rs:365`). They decide because the OS owns visibility and focus, and
 * a bubble's noise is judged there; no bridge seam carries that bit into the
 * page, so this is the same rule spelled with the browser's own words, read at
 * the moment it is asked — never latched from an event. A hidden document is
 * not in front, and neither is one whose window lost focus. A page that cannot
 * answer about focus (a test, an ancient WebView) is judged by visibility
 * alone — the phone's spelling, because Android has no focus bit to ask, not
 * the desktop's "a window we can't ask about is not in front" (`unwrap_or(false)`).
 */
export function in_front(doc = globalThis.document) {
	if (!doc || doc.hidden) return false
	return typeof doc.hasFocus !== "function" || doc.hasFocus()
}

/**
 * The debounced mark. `post(key, value)` is the one way out — the app wraps it
 * in its own nouns and door (chunk's `POST /chunk/read {chunk, modified}`,
 * tavla's `POST /conversations/{id}/seen {node}`), a test passes a fake box.
 * `advances(was, next)` is the app's verdict: is `next` a mark beside the
 * `was` this machine already holds or has taken? `set`/`clear` are
 * `setTimeout`/`clearTimeout`, so a test can wind the clock by hand.
 *
 * The newest value per key wins (a whole view renders between two writes, and
 * only what the person ended up looking at matters), a value already taken is
 * not written again, and a failed write keeps its mark: the next mark, or the
 * way-out flush, tries again. A mark that stays is the honest direction of
 * that failure.
 *
 * `stop()` is a holder's way out: what is owed is written, then the timer and
 * the retry go with the page — a callback outlives nothing (the same rule as
 * `apps/kurji/chats.js`'s `NAME_WAIT_MS` fix). A mark after stop is nothing.
 */
export function create_marks({
	post,
	advances = (was, next) => next !== was,
	delay = MARK_DELAY,
	set = (fn, ms) => setTimeout(fn, ms),
	clear = (t) => clearTimeout(t),
} = {}) {
	/** key → the newest value opened but not yet written. */
	let held = new Map()
	/** key → the newest value the box has taken, so a re-render that moved
	 *  nothing costs nothing. A failed write is not one. */
	const taken = new Map()
	let timer = null
	let stopped = false

	function write() {
		timer = null
		const batch = [...held]
		held = new Map()
		for (const [key, value] of batch) {
			Promise.resolve()
				.then(() => post(key, value))
				.then(() => {
					if (!stopped && !held.has(key)) taken.set(key, value)
				})
				.catch(() => {
					// Nothing newer was marked in the meantime: keep it, so a
					// later mark (or the way out) tries again. And a page that
					// is gone keeps nothing: there is nobody left to retry.
					if (!stopped && !held.has(key)) held.set(key, value)
				})
		}
	}

	/** This device opened `key` at `value`, in front. */
	function mark(key, value) {
		if (stopped || !key || value == null) return
		if (held.has(key) && !advances(held.get(key), value)) return
		if (taken.has(key) && !advances(taken.get(key), value)) return
		held.set(key, value)
		if (timer) clear(timer)
		timer = set(write, delay)
	}

	/** The way out: write now, everything still owed. A key is a guard, so a
	 *  flush for a record with nothing pending writes nothing at all — and a
	 *  switch that owes two records writes both (each was rendered). */
	function flush(key) {
		if (stopped) return
		if (key && !held.has(key)) return
		if (!held.size) return
		if (timer) clear(timer)
		write()
	}

	/** The holder is gone: what is owed goes now, then the timer and the
	 *  failed-post retry go with it. */
	function stop() {
		if (stopped) return
		flush()
		stopped = true
	}

	/** What is waiting, for a caller that wants to know (tests, mostly). */
	const pending = () => new Map(held)

	return { mark, flush, pending, stop }
}
