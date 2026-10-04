/**
 * The log's own scrolling (`lib/autoscroll.js`): **arriving** at a chat, and
 * **following** one.
 *
 * The two are one file because they meet at the same property, and the owner's
 * reports are what tells them apart (2026-10-03): *why do chats scroll all the way
 * to the bottom instead of just loading at the bottom automatically when opened* —
 * an arriving is a **placement**, not a scroll — and then *even the ease doesn't
 * work when going from milo's conversation to The Quatro groupchat*, which is the
 * arriving done as an ease: it starts wherever the last chat's log stood, and a
 * chat whose tail is far below can be left nowhere near it.
 *
 * Only two things outside the action are touched, and both are faked here: the
 * frames the ease asks for, and the observers that tell it the content grew.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { autoscroll, SETTLE_MS } from "./lib/autoscroll.js"

// ── the frames, and the observers, as counters the test drives ─────────────
let next_id = 0
let pending = new Map()
let observers = []

globalThis.requestAnimationFrame = (fn) => {
	const id = ++next_id
	pending.set(id, fn)
	return id
}
globalThis.cancelAnimationFrame = (id) => pending.delete(id)
globalThis.MutationObserver = class {
	constructor(cb) {
		this.cb = cb
		observers.push(this)
	}
	observe() {}
	disconnect() {}
}
globalThis.ResizeObserver = class {
	constructor(cb) {
		this.cb = cb
	}
	observe() {}
	disconnect() {}
}

/** Frames waiting for their turn — the ease is armed if there are any. */
const armed = () => pending.size

/** Run the frames that are waiting (the ease's own next step). */
const frame = () => {
	const due = [...pending.values()]
	pending.clear()
	for (const fn of due) fn()
}

/**
 * A log element — as much of one as the action touches: a scroll box that can be
 * grown, with its listeners kept where the test can fire them.
 */
function log({ height = 400, content = 0, busy = false, id = "milo" } = {}) {
	pending.clear()
	observers = []
	const listeners = new Map()
	const node = {
		clientHeight: height,
		scrollHeight: content,
		scrollTop: 0,
		addEventListener: (type, fn) => listeners.set(type, fn),
		removeEventListener: (type) => listeners.delete(type),
	}
	const act = autoscroll(node, { busy, id })
	const tail = () => node.scrollHeight - node.clientHeight
	return {
		node,
		act,
		tail,
		/** The content grew: a page of transcript, an image, a chart, a token. */
		grow(by) {
			node.scrollHeight += by
			for (const o of observers) o.cb()
		},
		/** A hand on the log — a wheel, a finger, a scrollbar. */
		hand(type = "wheel") {
			listeners.get(type)()
		},
		/** A scroll we did not write (the reader's, or the browser's own clamp). */
		movedTo(top) {
			node.scrollTop = top
			listeners.get("scroll")()
		},
	}
}

test("a chat opens at its tail, in the frame its content lands", () => {
	const milo = log()
	milo.grow(5000)
	assert.equal(milo.node.scrollTop, milo.tail(), "the tail, placed")
	assert.equal(armed(), 0, "and not one frame of easing: an opened chat does not scroll itself")
})

test("and every later arrival is placed too, until the chat has settled", () => {
	const milo = log()
	milo.grow(5000)
	milo.grow(1200) // an image, a chart, the next page of the transcript
	milo.grow(300)
	assert.equal(milo.node.scrollTop, milo.tail(), "still the tail")
	assert.equal(armed(), 0, "and still no ease to fall behind with")
})

test("a hand on the log ends the arriving", () => {
	const milo = log()
	milo.grow(5000)
	milo.hand("wheel")
	milo.grow(1000)
	assert.equal(armed(), 1, "from here the tail is *followed*")
	frame()
	assert.ok(milo.node.scrollTop > milo.tail() - 1000, "the ease has moved")
	assert.ok(milo.node.scrollTop < milo.tail(), "a quarter of the way, not the whole way in one frame")
})

test("and a chat that stops growing settles by itself", async () => {
	const milo = log()
	milo.grow(5000)
	await new Promise((r) => setTimeout(r, SETTLE_MS + 100))
	milo.grow(400)
	assert.equal(armed(), 1, "the arriving is over: the tail is followed again")
})

test("an answer that is already streaming is followed, not placed", () => {
	const milo = log({ busy: true })
	milo.grow(5000) // the transcript: the one placement
	assert.equal(milo.node.scrollTop, milo.tail(), "the chat still opens at its tail")
	milo.grow(20) // a token
	assert.equal(armed(), 1, "and from the first token on it is an ease")
	frame()
	assert.ok(milo.node.scrollTop < milo.tail(), "mid-flight, not jumped")
})

test("another chat arrives the same way, from wherever the last one stood", () => {
	const milo = log()
	milo.grow(5000)
	milo.hand("wheel") // the reader has taken this one
	milo.act.update({ busy: false, id: "quatro" })
	assert.equal(milo.node.scrollTop, milo.tail(), "placed, at the new chat's tail")
	milo.grow(3000) // The Quatro's transcript, still coming
	assert.equal(milo.node.scrollTop, milo.tail(), "and placed again as it lands")
	assert.equal(armed(), 0, "with no ease in it at all")
})

test("a turn always re-sticks, from wherever the reader left the log", () => {
	const milo = log()
	milo.grow(5000)
	milo.hand("wheel")
	milo.movedTo(0) // the reader has scrolled back into the history
	milo.act.update({ busy: true, id: "milo" }) // a turn starts
	frame()
	assert.ok(milo.node.scrollTop > 0, "the ease is following again")
})

test("a reader who scrolled back is not dragged forward again", () => {
	const milo = log()
	milo.grow(5000)
	milo.hand("wheel")
	milo.movedTo(1000) // reading the history
	milo.grow(2000) // an image lands at the tail
	frame()
	assert.equal(milo.node.scrollTop, 1000, "the tail is not ours any more")
})
