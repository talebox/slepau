/**
 * The drawer's open at its floor (`lib/pin.js`): **a touch device**, the standing
 * list, the rows that arrive late, and the hand that takes the list back.
 *
 * One thing outside the action is touched and it is faked here: the observer that
 * tells the pin the content grew. The nav's own box is a stub the test can grow
 * and scroll — the same shape `autoscroll.test.js` builds for the log.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { pin } from "./lib/pin.js"

let observers = []

globalThis.MutationObserver = class {
	constructor(cb) {
		this.cb = cb
		observers.push(this)
	}
	observe() {}
	disconnect() {}
}

/** The drawer's `nav`, as much of one as the action touches. */
function list({ height = 400, content = 0, on = true, key = "people" } = {}) {
	observers = []
	const listeners = new Map()
	const node = {
		clientHeight: height,
		scrollHeight: content,
		scrollTop: 0,
		addEventListener: (type, fn) => listeners.set(type, fn),
		removeEventListener: (type) => listeners.delete(type),
	}
	const act = pin(node, { on, key })
	return {
		node,
		act,
		floor: () => Math.max(node.scrollHeight - node.clientHeight, 0),
		/** Rows land on the list: a page of chats, a person's row, a tab's door. */
		grow(by) {
			node.scrollHeight += by
			for (const o of observers) o.cb()
		},
		/** A hands-on scroll: the reader moved the list themselves. */
		hand(top) {
			node.scrollTop = top
			listeners.get("scroll")()
		},
		/** A scroll event with no hand behind it — the one our own write raises. */
		scrolled() {
			listeners.get("scroll")()
		},
	}
}

test("the list opens at its floor, and again for every row that lands late", () => {
	// The drawer mounts with nothing drawn (`$conversations` not answered yet):
	// there is no floor to place, and nothing is written.
	const drawn = list()
	assert.equal(drawn.node.scrollTop, 0, "nothing to place yet")
	// The chats arrive: the floor is placed under the thumb, where a hand holds
	// the phone — not at the oldest chat, which is now the top.
	drawn.grow(5000)
	assert.equal(drawn.node.scrollTop, drawn.floor(), "the floor, placed as the rows land")
	// And the list keeps growing (a face decodes, a door row joins): still the floor.
	drawn.grow(300)
	assert.equal(drawn.node.scrollTop, drawn.floor(), "placed again on the next growth")
})

test("a hand takes the list: the pin lets go and stays let go", () => {
	const drawn = list()
	drawn.grow(5000)
	// The reader scrolled back into the older chats. Whatever the opening wanted
	// is over — a pin that follows a hand is a bug.
	drawn.hand(1200)
	drawn.grow(800)
	assert.equal(drawn.node.scrollTop, 1200, "the floor is not ours any more")
})

test("the scroll our own placement raised is not a hand", () => {
	const drawn = list()
	drawn.grow(5000)
	drawn.scrolled() // the event our own write raised
	drawn.grow(400)
	assert.equal(drawn.node.scrollTop, drawn.floor(), "no hand was there, and the pin held")
})

test("a search stands the pin down, and its answers read from their top", () => {
	const drawn = list()
	drawn.grow(5000)
	// A query replaces the standing list with the box's answers: newest first, its
	// top hit at the top (`lib/search.js::step`), so the floor is not theirs.
	drawn.act.update({ on: false, key: "people" })
	assert.equal(drawn.node.scrollTop, 0, "the answers start at their top")
	// The query is cleared: the standing list is back, and it opens at its floor.
	drawn.act.update({ on: true, key: "people" })
	assert.equal(drawn.node.scrollTop, drawn.floor(), "the list is back, at its floor")
})

test("a tab switch opens the other list at its own floor, a hand and all", () => {
	const drawn = list()
	drawn.grow(5000)
	drawn.hand(1000) // the reader took the People list
	// The Lyra tab is a *different* list, and its newest chat is at its floor too:
	// this is an opening, not the last list's scroll kept.
	drawn.act.update({ on: true, key: "lyra" })
	assert.equal(drawn.node.scrollTop, drawn.floor(), "the other list opens at its own floor")
})

test("a desk is untouched: nothing is placed while the pin is off", () => {
	const drawn = list({ on: false })
	drawn.grow(5000)
	assert.equal(drawn.node.scrollTop, 0, "the desk's list keeps its own top")
})
