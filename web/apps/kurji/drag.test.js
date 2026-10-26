import { test } from "node:test"
import assert from "node:assert/strict"
import { begin, end } from "./drag.js"

// A left, primary, mouse press — the only press that may start a seek.
const press = (id = 3) => ({ pointerId: id, button: 0, isPrimary: true, pointerType: "mouse" })
const lift = (id = 3) => ({ pointerId: id, button: 0, isPrimary: true, pointerType: "mouse" })

test("a left, primary press on a strip with a length takes the drag", () => {
	assert.equal(begin(null, press(), true), 3)
})

test("and nothing else does", () => {
	assert.equal(begin(null, press(), false), null, "no length to seek along")
	assert.equal(begin(null, { ...press(), button: 2 }, true), null, "a right-click is a menu's")
	assert.equal(begin(null, { ...press(), isPrimary: false }, true), null, "a second finger is a pinch's")
})

test("a hand already holding the strip keeps it", () => {
	assert.equal(begin(3, press(7), true), 3, "one hand at a time")
})

test("the lift seeks, once, and ends the drag", () => {
	assert.deepEqual(end(3, lift(), "pointerup"), { held: null, seek: true })
})

test("a cancel and a capture lost end the drag without a seek", () => {
	assert.deepEqual(end(3, lift(), "pointercancel"), { held: null, seek: false })
	assert.deepEqual(end(3, lift(), "lostpointercapture"), { held: null, seek: false })
})

test("another pointer's lift is not this drag's", () => {
	assert.deepEqual(end(3, lift(7), "pointerup"), { held: 3, seek: null })
	assert.deepEqual(end(3, { ...lift(), button: 0, pointerId: 7 }, "pointercancel"), {
		held: 3,
		seek: null,
	})
})

test("a lift with no drag standing changes nothing", () => {
	assert.deepEqual(end(null, lift(), "pointerup"), { held: null, seek: null })
})
