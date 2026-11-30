/**
 * **One clock and one fake box, for the one read machine.**
 *
 * Chunk's and tavla's suites each carried a copy of this harness beside a copy
 * of the machine; the machine is `common/stores/read.js` now, so the harness is
 * here once. A `.mjs`, not a `.test.js`: importing a test would run its cells
 * again in every suite that only wanted a clock.
 */

/** Let the write promise (and its failure path) settle. */
export const settle = () => new Promise((resolve) => setTimeout(resolve, 0))

/** A hand-wound clock: `set` collects the callback, `wind()` runs whatever is
 *  waiting, `waiting()` says how many timers there are. */
export function clock() {
	let next = 0
	const timers = new Map()
	return {
		set: (fn) => {
			timers.set(++next, fn)
			return next
		},
		clear: (id) => timers.delete(id),
		wind: () => {
			const all = [...timers]
			timers.clear()
			for (const [, fn] of all) fn()
		},
		waiting: () => timers.size,
	}
}

/**
 * A fake box: what was posted, and whether it lands. `fails` is `true` (every
 * write refused) or a number (the first `fails` writes refused, then landing),
 * which is how a suite says "the post failed and the next try did not".
 *
 * The two apps hand `post` different nouns — chunk one `{chunk, modified}`,
 * tavla a `(conversation, node)` pair — so the fake records the arguments
 * exactly as the app's own `post` made them, and each suite asserts in its own
 * words (the shared pin maps them back to a pair).
 */
export function box({ fails = false } = {}) {
	const written = []
	let refusals = typeof fails === "number" ? fails : 0
	return {
		written,
		post: (...args) => {
			const refused = typeof fails === "number" ? refusals-- > 0 : fails
			if (refused) return Promise.reject("offline")
			written.push(args.length === 1 ? args[0] : args)
			return Promise.resolve()
		},
	}
}
