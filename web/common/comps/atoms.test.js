/**
 * **A drawing clock outlives no owner.** `Atoms` breathes: at the end of a
 * `loop` pass it waits 600 ms and starts the next one. That wait is the one
 * handle a frame cannot hold — `onDestroy` cancels the rAF for free, but the
 * `setTimeout` the *previous* pass armed survived the destroy and started a
 * loop nobody was drawing, for the life of the page. The same class as
 * `Machine.svelte`'s frame that never re-armed, from the other side: a clock
 * must not outlive the thing it draws for.
 *
 * A source guard, deliberately, in `user_img.test.js`'s idiom: web's
 * `node --test` has no DOM lane (`docs/app_testing.md` lane 3 is still a
 * plan), so what can be held here is the shape that makes the leak
 * impossible — the handle kept, every exit that cancels a frame cancelling
 * the timer too, and a `loop` turned off mid-breath stopping it.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

const src = readFileSync(new URL("./Atoms.svelte", import.meta.url), "utf8")
const destroy = src.slice(src.indexOf("onDestroy("))

test("the breath's handle is kept, and the destroy cancels what starts it", () => {
	// the leak's shape was a `setTimeout` whose handle was thrown away
	assert.match(src, /timer = setTimeout\(/, "the breath's handle is kept, never dropped")
	// `onDestroy` is the only contract an unmount gives the comp: the frame
	// *and* the timer that would start the next one
	assert.match(destroy, /cancelAnimationFrame\(raf\)/, "the frame is still cancelled")
	assert.match(destroy, /clearTimeout\(timer\)/, "…and so is the breath's timer")
	// a `loop` turned off mid-breath stops it too — the prop is the owner
	assert.match(src, /\$: if \(!loop\) clearTimeout\(timer\)/)
	// the breath still restarts the clock it paused: the feature is not the bug
	assert.match(src, /timer = setTimeout\(\(\) => \{[\s\S]*?raf = requestAnimationFrame\(tick\)/)
})

test("Atoms still compiles", () => {
	const { warnings } = compile(src, { generate: "dom", filename: "Atoms.svelte" })
	assert.ok(
		!warnings.some((w) => w.code === "unused-export-let"),
		warnings.map((w) => w.message).join("; ")
	)
})
