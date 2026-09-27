/**
 * `lib/tab.js`'s `counted`: the one reading of "a count that did not change
 * writes nothing", shared by the tab's own `badge` and the budget's injected
 * `speak` (`notices.js`). The browser half — title, favicon, Notification —
 * needs a DOM and stays out of `node --test`.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { counted } from "./lib/tab.js"

test("the same count twice is one call; a changed count is a call", () => {
	const said = []
	const badge = counted((n) => said.push(n))
	badge(2)
	badge(2)
	assert.deepEqual(said, [2], "a count that did not change writes nothing")
	badge(3)
	badge(3)
	badge(0)
	badge(0)
	assert.deepEqual(said, [2, 3, 0], "each change is said once")
})

test("a count that is not a finite number reads as 0, and is only said once", () => {
	const said = []
	const badge = counted((n) => said.push(n))
	badge(NaN)
	badge(Infinity)
	badge(-1)
	badge(undefined)
	assert.deepEqual(said, [0], "every not-a-count is the same zero, said once")
	badge(0)
	assert.deepEqual(said, [0], "and zero was already said")
})
