/**
 * **Bouncing and cancelling are two different acts, and only one of them used
 * to work.** `debounce(handler, ms, id)` replaces whatever `id` had pending;
 * `debounce_clear(id)` drops it. The second one cleared the *generator* —
 * `timers[id]` is a function, not the timeout handle — so nothing was
 * cancelled: `Edit.svelte`'s destroyed editor still landed its autosave, and a
 * test's scheduled write fired into whichever test came next (`#318` found it,
 * as a flake — the same sentence appearing twice in a screenshot it could not
 * reproduce on demand).
 *
 * The windows here are wide on purpose (a run is asked for in 10ms and looked
 * for after 120): this is a file about time, and a cell that races the clock is
 * the flake it exists to prevent.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { debounce, debounce_clear, debounceGenerator } from "./timeout.js"

/** Wait longer than any delay this file schedules */
const settled = () => new Promise((r) => setTimeout(r, 120))

test("debounce_clear drops the run that was scheduled", async () => {
	let ran = 0
	debounce(() => ran++, 10, "cell-clear")
	debounce_clear("cell-clear")
	await settled()
	assert.equal(ran, 0, "the cleared run never happened")
})

test("…and the id is still usable afterwards", async () => {
	let ran = 0
	debounce(() => ran++, 10, "cell-reuse")
	debounce_clear("cell-reuse")
	debounce(() => ran++, 10, "cell-reuse")
	await settled()
	assert.equal(ran, 1, "one run, the one nobody cancelled")
})

test("a bounce replaces the run before it", async () => {
	const said = []
	debounce(() => said.push("first"), 10, "cell-bounce")
	debounce(() => said.push("second"), 10, "cell-bounce")
	await settled()
	assert.deepEqual(said, ["second"], "the second run is the one that stands")
})

test("one generator holds one handle, and clearing it twice is nothing", async () => {
	let ran = 0
	const bounce = debounceGenerator()
	bounce(() => ran++, 10)
	bounce.clear()
	bounce.clear()
	await settled()
	assert.equal(ran, 0, "nothing ran, and the second clear did not throw")
	// and it still works after that
	bounce(() => ran++, 10)
	await settled()
	assert.equal(ran, 1)
})
