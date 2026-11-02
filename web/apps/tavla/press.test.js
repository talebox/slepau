/**
 * The press rules, held without a browser (`lib/press.js`): where a menu
 * stands, and when a hand asked for it.
 *
 * `anchor_below` and `clamp_menu` are arithmetic over a rect and a viewport —
 * both handed in, so the rule is held with stubs. `press` is the action the
 * two message components attach; a fake node records its three listeners and
 * the test fires them with a pointer and a target of its own.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { anchor_below, clamp_menu, long_press, opens_menu, over_prose, press } from "./lib/press.js"

test("a menu opened by a button stands under it, at its own left edge", () => {
	const el = { getBoundingClientRect: () => ({ left: 120, bottom: 64 }) }
	assert.deepEqual(anchor_below(el), { x: 120, y: 68 }, "the button's own column, just below it")
	assert.deepEqual(anchor_below(null), { x: 8, y: 8 }, "nothing to measure: the quiet corner")
	assert.deepEqual(anchor_below({}), { x: 8, y: 8 })
})

test("the clamp keeps the box in the window, and never past its margin", () => {
	// A hand at the top left: the margin stands.
	assert.deepEqual(clamp_menu({ x: 0, y: 0 }, 3, 1280, 800), { x: 8, y: 8 })
	// A hand at the bottom right: the box is pulled back in, rows and all.
	const n = 3
	assert.deepEqual(clamp_menu({ x: 1279, y: 799 }, n, 1280, 800), {
		x: 1280 - 220,
		y: 800 - (n * 2.6 * 16 + 48),
	})
	// Somewhere in the middle nothing moves at all.
	assert.deepEqual(clamp_menu({ x: 300, y: 200 }, n, 1280, 800), { x: 300, y: 200 })
	// No point at all is the quiet corner, exactly as a button's is.
	assert.deepEqual(clamp_menu(undefined, 1, 1280, 800), { x: 8, y: 8 })
	// A short menu needs less room than a long one: the same hand opens lower.
	const at = { x: 10, y: 799 }
	assert.ok(clamp_menu(at, 1, 1280, 800).y > clamp_menu(at, 6, 1280, 800).y)
})

test("a long-press over prose is the platform's own; anywhere else it is the menu's", () => {
	const prose = { closest: (sel) => (sel.includes("p") ? {} : null) }
	assert.ok(over_prose(prose), "a paragraph keeps its own long-press")
	assert.ok(!over_prose({ closest: () => null }), "a media tile is not prose")
	assert.ok(!over_prose(null), "nothing under the hand is not prose either")
})

/** A node that keeps what the action attached, and lets a test fire it. */
function fake_node() {
	const handlers = new Map()
	return {
		addEventListener: (name, fn) => handlers.set(name, fn),
		removeEventListener: (name) => handlers.delete(name),
		fire(name, event) {
			handlers.get(name)(event)
			return event
		},
		held: () => handlers.size,
	}
}

const pointer = (fields = {}) => ({
	pointerType: "mouse",
	clientX: 40,
	clientY: 40,
	defaultPrevented: false,
	preventDefault() {
		this.defaultPrevented = true
	},
	stopPropagation() {},
	...fields,
})

test("the menu's rule, in one place: the browser's over a selection, the app's elsewhere", () => {
	// A plain right-click anywhere on the message is the app's — prose included:
	// a deliberately opened surface is allowed its words.
	assert.equal(opens_menu({ pointer: "mouse", prose: true }), "app")
	assert.equal(opens_menu({ pointer: "mouse" }), "app")
	// **A right-click over selected words is the browser's own menu**, and
	// nothing is prevented: that is where a person means Copy-of-the-passage.
	assert.equal(opens_menu({ pointer: "mouse", prose: true, selected: true }), "native")
	assert.equal(opens_menu({ pointer: "mouse", selected: true }), "native")
	// Shift+right-click is the browser's anywhere — undiscoverable insurance
	// for the day a body of text ends up outside `PROSE`.
	assert.equal(opens_menu({ pointer: "mouse", prose: true, shift: true }), "native")
	// A finger's long-press over prose is the platform's; off prose it is ours.
	assert.equal(opens_menu({ pointer: "touch", prose: true }), "native")
	assert.equal(opens_menu({ pointer: "touch", prose: false }), "app")
	assert.equal(opens_menu({ pointer: "touch", prose: false, selected: true }), "native")
	// In selection mode the right button is swallowed: no menu, and not the
	// platform's either — the mode owns the message.
	assert.equal(opens_menu({ picking: true, pointer: "mouse" }), "none")
	assert.equal(opens_menu({ picking: true, pointer: "mouse", selected: true }), "none")
})

test("a right click over a selection is left to the browser, and opens nothing", () => {
	const node = fake_node()
	const asked = []
	press(node, { picking: false, on_menu: (at) => asked.push(at), on_pick: () => {} })
	// `press` reads the live selection off `window` — there is no DOM here, so
	// the rule itself is held by `opens_menu` above; this holds the wiring: an
	// *empty* selection is the app's menu, exactly as before.
	const ev = node.fire("contextmenu", pointer({ clientX: 12, clientY: 34 }))
	assert.deepEqual(asked, [{ x: 12, y: 34 }])
	assert.ok(ev.defaultPrevented, "the app's menu takes the event")
})

test("a right-click opens the menu where the hand is; in selection mode it is not the menu's", () => {
	const node = fake_node()
	const asked = []
	let params = { picking: false, on_menu: (at) => asked.push(at), on_pick: () => {} }
	press(node, params)

	node.fire("contextmenu", pointer({ clientX: 300, clientY: 120 }))
	assert.deepEqual(asked, [{ x: 300, y: 120 }], "the menu is placed at the hand")

	// A finger on prose: the platform's own long-press, and nothing opens.
	params.picking = false
	node.fire("pointerdown", pointer({ pointerType: "touch", clientX: 10, clientY: 10 }))
	const on_prose = node.fire(
		"contextmenu",
		pointer({ clientX: 10, clientY: 10, target: { closest: () => ({}) } })
	)
	assert.ok(!on_prose.defaultPrevented, "prose keeps the platform's own menu")
	assert.equal(asked.length, 1)

	// Selection mode: a hand asking for a menu picks instead.
	params.picking = true
	const in_mode = node.fire("contextmenu", pointer())
	assert.ok(in_mode.defaultPrevented, "the platform's menu never opens in the mode")
	assert.equal(asked.length, 1, "and nothing is placed")

	press(node, { picking: false, on_menu: () => {}, on_pick: () => {} }).destroy()
	assert.equal(node.held(), 0, "the action takes its listeners with it")
})

test("a tap in selection mode picks; a hand that moved is still a drag", () => {
	const node = fake_node()
	const picks = []
	press(node, { picking: true, on_menu: () => {}, on_pick: () => picks.push(1) })

	node.fire("pointerdown", pointer({ clientX: 100, clientY: 100 }))
	node.fire("click", pointer({ clientX: 100, clientY: 100 }))
	assert.equal(picks.length, 1, "a still tap picks")

	node.fire("pointerdown", pointer({ clientX: 100, clientY: 100 }))
	node.fire("click", pointer({ clientX: 130, clientY: 100 }))
	assert.equal(picks.length, 1, "a hand that moved is selecting words, not tapping")
})

// ── the long press (the composer's attach clip, `long_press`) ─────────────

const settle = () => new Promise((resume) => setTimeout(resume, 0))

test("a held clip opens the second verb, and the click that follows is swallowed", async () => {
	const node = fake_node()
	const clicks = []
	const presses = []
	const action = long_press(node, {
		delay: 0,
		on_click: () => clicks.push(1),
		on_press: () => presses.push(1),
	})

	node.fire("pointerdown", pointer({ pointerType: "touch" }))
	await settle()
	assert.deepEqual(presses, [1], "a hold that outlasts the delay is the press")

	// The browser lands a click on release even after a long press; it must not
	// also fire the tap's verb (the composer's clip would open the media picker
	// on top of the emoji surface).
	const after = node.fire("click", pointer())
	assert.ok(after.defaultPrevented, "the trailing click is swallowed")
	assert.deepEqual(clicks, [], "…and is not a second verb")

	// A hand that lifts at once is a tap: the click is the clip's own.
	node.fire("pointerdown", pointer({ pointerType: "touch" }))
	node.fire("pointerup", pointer())
	await settle()
	node.fire("click", pointer())
	assert.deepEqual(clicks, [1], "a tap opens the clip's ordinary door")
	assert.deepEqual(presses, [1], "…and never the hold's")

	action.destroy()
	assert.equal(node.held(), 0, "the action takes its listeners with it")
})

test("a hold that slides off, lifts early or is cancelled never fires", async () => {
	const presses = []
	const node = fake_node()
	long_press(node, { delay: 0, on_press: () => presses.push(1) })

	node.fire("pointerdown", pointer())
	node.fire("pointerleave", pointer())
	await settle()
	assert.deepEqual(presses, [], "a hand that left never held")

	node.fire("pointerdown", pointer())
	node.fire("pointercancel", pointer())
	await settle()
	assert.deepEqual(presses, [], "a cancelled pointer never held")

	// A right-click is a menu's, never a hold.
	node.fire("pointerdown", pointer({ pointerType: "mouse", button: 2 }))
	await settle()
	assert.deepEqual(presses, [])
})
