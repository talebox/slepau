/**
 * **The stage's gesture, without a browser** (`docs/vidni.md` §7.10): a hold of
 * the ground opens one sheet, a tap never does, a press that starts on a
 * control is not the stage's, and a second hold while the sheet is up does not
 * stack. The controller takes its clock from the caller, so these are one line
 * each — `Vidni.svelte` owns the listeners, the timer and the sheet itself.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { DRIFT_PX, HOLD_MS, on_ground, press_hold } from "./hold.js"

/** A target whose `closest` answers as the DOM's does: a button a press lands
 *  on, or the stage's ground (an SVG gear, the cover, the section). */
const control = () => ({ closest: () => ({ tagName: "BUTTON" }) })
const ground = () => ({ closest: () => null })

test("the threshold is §7.10's ~2 s, and a press has a drift budget", () => {
	assert.equal(HOLD_MS, 2000)
	assert.equal(DRIFT_PX, 12)
	assert.equal(on_ground(ground()), true)
	assert.equal(on_ground(control()), false)
	assert.equal(on_ground(null), true, "a keyboard event on document is ground")
})

test("a hold of ≥ the threshold fires once", () => {
	const g = press_hold()
	const press = g.down(ground(), { at: 0 })
	assert.ok(press, "the ground takes a press")
	assert.equal(g.wait(0), HOLD_MS)
	assert.equal(g.tick(HOLD_MS - 1), false, "a frame short is not a hold")
	assert.equal(g.tick(HOLD_MS), true, "the threshold is the hold")
	assert.equal(g.tick(HOLD_MS + 5000), false, "a spent press cannot fire twice")
	assert.equal(g.press, null)
})

test("a tap does not: letting go before the threshold spends the press", () => {
	const g = press_hold()
	g.down(ground(), { at: 0 })
	g.up()
	assert.equal(g.tick(HOLD_MS + 1), false, "no press, no hold")
	assert.equal(g.wait(HOLD_MS), null)
})

test("a hold starting on a control does not", () => {
	const g = press_hold()
	assert.equal(g.down(control(), { at: 0 }), null, "a button's press is its own")
	assert.equal(g.tick(HOLD_MS + 1), false)
})

test("a press that wanders is a scrub, not a hold", () => {
	const g = press_hold()
	g.down(ground(), { at: 0, x: 10, y: 10 })
	assert.ok(g.move(10, 10 + DRIFT_PX), "inside the budget it is still a hold")
	assert.equal(g.move(10, 10 + DRIFT_PX + 1), null, "past it the press is spent")
	assert.equal(g.tick(HOLD_MS + 1), false)
})

test("a second hold while the sheet is open does not stack", () => {
	const g = press_hold()
	g.down(ground(), { at: 0 })
	assert.equal(g.tick(HOLD_MS), true, "the first hold opens the sheet")
	assert.equal(g.down(ground(), { at: HOLD_MS + 10, open: true }), null, "the sheet refuses a second")
	assert.equal(g.tick(HOLD_MS * 2), false, "and there is nothing to fire")
})
