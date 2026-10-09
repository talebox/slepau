/**
 * The history seam, pinned (`seam.js`).
 *
 * What the seam prevents is a blank page — the island left mounted with no
 * route for the URL — and no unit test can see a blank page. What it *can*
 * see is whether the seam fires, which is the whole mechanism: fires on a
 * push, on a replace and on a back/forward; doesn't fire under `hold`; and
 * never swallows the call it wrapped. The rest (does the swap look right)
 * needs a browser and a person, and shell.js says so.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { watch_history } from "./seam.js"

/** A window with just the two things the seam touches. */
function fake() {
	const calls = []
	const listeners = { popstate: [] }
	return {
		calls,
		pop: () => listeners.popstate.forEach((l) => l()),
		scope: {
			history: {
				pushState: (state, title, url) => (calls.push(["push", url]), "pushed"),
				replaceState: (state, title, url) => (calls.push(["replace", url]), "replaced"),
			},
			addEventListener: (name, l) => listeners[name].push(l),
		},
	}
}

test("a pushState is a swap", () => {
	const w = fake()
	let moved = 0
	watch_history(() => moved++, w.scope)
	w.scope.history.pushState(null, "", "/app/chunk/well")
	assert.equal(moved, 1)
	assert.deepEqual(w.calls, [["push", "/app/chunk/well"]], "the real call still happened")
})

test("a replaceState is a swap too — the island doesn't own the new path either way", () => {
	const w = fake()
	let moved = 0
	watch_history(() => moved++, w.scope)
	w.scope.history.replaceState(null, "", "/app/kurji")
	assert.equal(moved, 1)
	assert.deepEqual(w.calls, [["replace", "/app/kurji"]])
})

test("a back/forward is a swap", () => {
	const w = fake()
	let moved = 0
	watch_history(() => moved++, w.scope)
	w.pop()
	w.pop()
	assert.equal(moved, 2)
})

test("the wrapper hands back what the real call returned", () => {
	const w = fake()
	watch_history(() => {}, w.scope)
	assert.equal(w.scope.history.pushState(null, "", "/app"), "pushed")
	assert.equal(w.scope.history.replaceState(null, "", "/app"), "replaced")
})

test("hold shuts the seam for the caller doing its own swap — and only for it", () => {
	const w = fake()
	let moved = 0
	const hold = watch_history(() => moved++, w.scope)
	hold(() => w.scope.history.pushState(null, "", "/app/tavla"))
	assert.equal(moved, 0, "the dive brought its own cover")
	assert.deepEqual(w.calls, [["push", "/app/tavla"]], "…and still moved the URL")
	w.scope.history.pushState(null, "", "/app/vreji")
	assert.equal(moved, 1, "the next one is the seam's again")
})

test("hold nests, and a throw inside it doesn't leave the seam shut", () => {
	const w = fake()
	let moved = 0
	const hold = watch_history(() => moved++, w.scope)
	hold(() => {
		hold(() => w.scope.history.pushState(null, "", "/app/a"))
		// the outer hold is still shut after the inner one returned
		w.scope.history.pushState(null, "", "/app/b")
	})
	assert.equal(moved, 0)
	assert.throws(() =>
		hold(() => {
			throw new Error("navigate refused")
		})
	)
	w.scope.history.pushState(null, "", "/app/c")
	assert.equal(moved, 1, "a seam stuck shut is the footgun back, silently")
})

test("hold returns what it ran", () => {
	const w = fake()
	const hold = watch_history(() => {}, w.scope)
	assert.equal(
		hold(() => 7),
		7
	)
})

test("wrapping a wrapper composes — the app's bridge wraps these two first", () => {
	// `app/src/bridge.js` wraps pushState/replaceState from an init script that
	// runs before this bundle. Ours must call its, not the raw one.
	const w = fake()
	const seen = []
	for (const name of ["pushState", "replaceState"]) {
		const real = w.scope.history[name]
		w.scope.history[name] = (state, title, url) => (seen.push(name), real(state, title, url))
	}
	let moved = 0
	watch_history(() => moved++, w.scope)
	w.scope.history.pushState(null, "", "/app/chunk")
	assert.deepEqual(seen, ["pushState"], "the bridge's wrapper still ran")
	assert.equal(moved, 1)
	assert.deepEqual(w.calls, [["push", "/app/chunk"]])
})
