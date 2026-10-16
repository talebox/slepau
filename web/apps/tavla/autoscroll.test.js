/**
 * The log's own scrolling (`lib/autoscroll.js`): **arriving** at a chat,
 * **following** one, and **standing parked** on a window's address.
 *
 * They are one file because they meet at the same property, and the owner's
 * reports are what tells them apart (2026-10-03): *why do chats scroll all the way
 * to the bottom instead of just loading at the bottom automatically when opened* —
 * an arriving is a **placement**, not a scroll — and then *even the ease doesn't
 * work when going from milo's conversation to The Quatro groupchat*, which is the
 * arriving done as an ease: it starts wherever the last chat's log stood, and a
 * chat whose tail is far below can be left nowhere near it. **Parked** is the
 * third act and the opposite of both: the drawn list is a bounded page around a
 * node in old history, so nothing here moves the log and no scroll of it is a
 * hand — the cells below pin that silence, the prepend's arithmetic, and the
 * jump's own beat.
 *
 * Three things outside the action are touched, and all three are faked here: the
 * frames the ease asks for, the observers that tell it the content grew, and the
 * log's own box — a row's place, which is what `hold_place`/`resume_place` read.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { autoscroll, hold_place, in_keyboard, keep_tail, KEYBOARD, mark_keyboard, park_shift, resume_place, SETTLE_MS } from "./lib/autoscroll.js"
import { LIT_MS } from "./lib/jump.js"

// ── the frames, and the observers, as counters the test drives ─────────────
let next_id = 0
let pending = new Map()
let observers = []
/** The ResizeObserver callbacks — the log's own box changing (the keyboard's
 *  inset padding the activity), separate from the MutationObservers' growth. */
let resizers = []
/** The composer's own keyboard event, and the viewport's resize, both window
 *  listeners the action registers — captured so a cell can fire them. */
let keyboard_listeners = []
let viewport_listeners = []

globalThis.requestAnimationFrame = (fn) => {
	const id = ++next_id
	pending.set(id, fn)
	return id
}
globalThis.cancelAnimationFrame = (id) => pending.delete(id)
globalThis.addEventListener = (type, fn) => {
	if (type === KEYBOARD) keyboard_listeners.push(fn)
}
globalThis.removeEventListener = (type, fn) => {
	if (type === KEYBOARD) keyboard_listeners = keyboard_listeners.filter((f) => f !== fn)
}
globalThis.visualViewport = {
	addEventListener: (type, fn) => {
		if (type === "resize") viewport_listeners.push(fn)
	},
	removeEventListener: (type, fn) => {
		viewport_listeners = viewport_listeners.filter((f) => f !== fn)
	},
}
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
		resizers.push(this)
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
 * grown, its listeners kept where the test can fire them, the rows it has drawn
 * (by the node key they wear), and the `dataset` a jump marks.
 */
function log({ height = 400, content = 0, busy = false, id = "milo", parked = false } = {}) {
	pending.clear()
	observers = []
	resizers = []
	keyboard_listeners = []
	viewport_listeners = []
	const listeners = new Map()
	/** The drawn rows, by key: what `hold_place` and `resume_place` query. */
	const rows = new Map()
	const node = {
		clientHeight: height,
		scrollHeight: content,
		scrollTop: 0,
		dataset: {},
		// The log's box, its top edge at 0: a row's viewport top is its own place
		// less the log's scroll, so `place_of` reads the row's place in the content
		// wherever the log happens to stand.
		getBoundingClientRect: () => ({ top: 0 }),
		querySelector: (sel) => {
			const m = /^\.msg\[data-node="(.*)"\]$/.exec(sel)
			return (m && rows.get(m[1])) || null
		},
		addEventListener: (type, fn) => listeners.set(type, fn),
		removeEventListener: (type) => listeners.delete(type),
	}
	const act = autoscroll(node, { busy, id, parked })
	const tail = () => node.scrollHeight - node.clientHeight
	return {
		node,
		act,
		tail,
		/** Draw a row for `key`, standing `top` pixels into the log's content. */
		draw(key, top) {
			const row = { top, getBoundingClientRect: () => ({ top: row.top - node.scrollTop }) }
			rows.set(key, row)
			return row
		},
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
		/** The composer's field taking or losing focus: the keyboard opening or
		 *  closing (`Composer.svelte`'s own window event). */
		keyboard() {
			for (const fn of keyboard_listeners) fn()
		},
		/** The viewport itself resizing — the IME inset settling, a rotation. */
		viewport() {
			for (const fn of viewport_listeners) fn()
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

// ── parked: a window's address, and the prepend that keeps it ─────────────

test("the prepend's own arithmetic: the height that landed above, clamped at the top", () => {
	// A page of older history — 600px of it — is inserted over the eye. The log's
	// own `overflow-anchor: none` (`index.scss`) is deliberate, so the browser will
	// not hold the place: this arithmetic is what does.
	assert.equal(park_shift(1000, 40, 640), 1600, "the scroll grows by exactly what landed above")
	assert.equal(park_shift(1000, 640, 40), 400, "and it shrinks by the same")
	assert.equal(park_shift(30, 640, 40), 0, "and never above the log's own top")
	assert.equal(park_shift(30, 40, 640), 630, "a row pushed down at the top of the log holds it there")
})

test("a parked log is not dragged to the tail by a turn", () => {
	const milo = log()
	milo.grow(5000) // the transcript: the chat opens at its tail
	milo.act.update({ parked: true, busy: false, id: "milo" }) // the window opens around a node
	assert.equal(milo.node.scrollTop, milo.tail(), "entering the window moves nothing by itself")
	milo.hand()
	milo.movedTo(1000) // the address restored: the eye is mid-history
	milo.act.update({ busy: true, id: "milo" }) // …and a turn starts in this chat
	milo.grow(2000) // a token, an image, the next page of the answer
	assert.equal(milo.node.scrollTop, 1000, "the reader's place, untouched")
	assert.equal(armed(), 0, "and no frame of easing with a tail to run to")
})

test("while parked a growth places nothing, and a hand arms no ease", () => {
	const milo = log()
	milo.grow(5000)
	milo.act.update({ parked: true, busy: false, id: "milo" })
	milo.movedTo(1000) // the window's address
	milo.grow(2000) // the page around it lands under the eye
	assert.equal(milo.node.scrollTop, 1000, "nothing is placed: the tail is not even drawn")
	assert.equal(armed(), 0, "and no frame of easing is armed")
	milo.hand("wheel") // a hand while parked — with the arriving over, this would ease
	milo.movedTo(600)
	assert.equal(armed(), 0, "and a scroll of a parked log is never read as a hand")
})

test("leaving the window lands at the tail, and is an arriving again", () => {
	const milo = log()
	milo.grow(5000)
	milo.act.update({ parked: true, busy: false, id: "milo" })
	milo.movedTo(1000)
	milo.act.update({ parked: false, busy: false, id: "milo" }) // the reader asked for the newest
	assert.equal(milo.node.scrollTop, milo.tail(), "the newest page, placed")
	milo.grow(3000) // …and everything of it is still coming
	assert.equal(milo.node.scrollTop, milo.tail(), "placed again as it lands")
	assert.equal(armed(), 0, "an arriving is a placement, never an ease")
})

test("a prepend holds the row the eye is on, and puts it back where it stood", () => {
	const milo = log()
	milo.grow(5000)
	milo.act.update({ parked: true, busy: false, id: "milo" })
	milo.movedTo(1000) // the eye, parked mid-history
	const row = milo.draw("b", 40) // the window's first drawn row
	const held = hold_place(milo.node, "b")
	assert.deepEqual(held, { key: "b", top: 40 }, "where the row stands, in scroll pixels")
	// The page above lands: 600px of older history, and every row it holds is
	// pushed down by it.
	row.top += 600
	milo.grow(600)
	assert.equal(milo.node.scrollTop, 1000, "the log's own scroll does not follow the growth")
	assert.equal(resume_place(milo.node, held), true, "the row is drawn: the hold is resumed")
	assert.equal(milo.node.scrollTop, 1600, "the scroll grew by exactly the height above")
	// A row the window has not drawn yet is nothing to hold, and nothing to write.
	assert.equal(hold_place(milo.node, "a"), null, "no row, no place")
	milo.node.scrollTop = 700
	assert.equal(resume_place(milo.node, null), false, "a hold that held nothing")
	assert.equal(resume_place(milo.node, { key: "a", top: 10 }), false, "…and a row that is not drawn yet")
	assert.equal(milo.node.scrollTop, 700, "and nothing was written")
})

test("a fold is the prepend's own arithmetic: the row the eye is on stands where it stood", () => {
	// A row's body opens where it was clamped (`Clamp.svelte`'s `Show more`): the words
	// that were held back are drawn, and every row below the fold moves down by exactly
	// that height — the layout change a prepend is, in the other direction. The log's
	// own `overflow-anchor: none` (`index.scss`) is deliberate, so the same hold and
	// resume that keep a reader's place under a page is what keeps it under a fold
	// (`Log.svelte::more_long`).
	const milo = log()
	milo.grow(8000)
	milo.act.update({ parked: true, busy: false, id: "milo" })
	milo.movedTo(2000) // the eye, parked mid-history
	const row = milo.draw("n2", 1900) // the row the eye is on, under the one that folds
	const held = hold_place(milo.node, "n2")
	row.top += 640 // 24rem of words that were cut are drawn above it
	milo.grow(640)
	assert.equal(milo.node.scrollTop, 2000, "the log's own scroll does not follow the growth")
	assert.equal(resume_place(milo.node, held), true, "the row is drawn: the hold is resumed")
	assert.equal(milo.node.scrollTop, 2640, "and the eye stands where it stood")
})

test("a jump's own beat is not a hand, and the beat is only a span", () => {
	const milo = log({ busy: true })
	milo.grow(5000) // the transcript: placed at the tail, and the arriving over (a turn streams)
	milo.node.dataset.jump = String(Date.now() + LIT_MS) // the jump marks the log for its landing
	const stood = milo.tail() - 5
	milo.movedTo(stood) // the landing scrolls the log back, with no hand in it
	assert.equal(armed(), 0, "no ease is armed by a scroll no hand made")
	milo.grow(2000) // the page the window opened draws under the eye
	assert.equal(armed(), 0, "and a growth places nothing inside the beat")
	assert.equal(milo.node.scrollTop, stood, "the log stands where the jump left it")
	// An instant, not a state: past the beat the same act is a hand's again.
	milo.node.dataset.jump = String(Date.now() - 1)
	milo.movedTo(milo.tail() - 5)
	assert.equal(armed(), 1, "past it the log is the log: the tail is followed as it always was")
})

// ── the keyboard: layout, not a hand ──────────────────────────────────────

test("the keyboard's beat is an instant, jumping's own shape", () => {
	const node = { dataset: {} }
	mark_keyboard(node, 100, 1000)
	assert.equal(in_keyboard(node, 1050), true, "inside the span")
	assert.equal(in_keyboard(node, 1100), false, "a past instant is not a keyboard")
	assert.equal(in_keyboard({}, 1), false, "no dataset, no keyboard — a stub never throws")
})

test("keep the tail across a keyboard's own layout change, and only for the pinned", () => {
	// The reader was pinned at the tail *before* the change: keep them there,
	// however far the keyboard's inset moved it. The IME pads the activity by its
	// own height, so the distance *is* the keyboard — which is exactly the number
	// the near-the-bottom net reads as "scrolled away" (the coin flip).
	assert.equal(keep_tail({ stick: true, distance: 300 }), true, "a pinned reader survives the IME inset")
	assert.equal(keep_tail({ stick: true, distance: 5000, after: false }), true)
	// A reader who was reading history is not dragged to the tail.
	assert.equal(keep_tail({ stick: false, distance: 300, after: true }), false, "mid-history stays put")
	// …unless the change barely moved the tail and landed inside the window.
	assert.equal(keep_tail({ stick: false, distance: 10, after: true }), true)
	assert.equal(keep_tail({ stick: false, distance: 10, after: false }), false, "outside the window, nothing moves")
	assert.equal(keep_tail({}), false)
})

test("the soft keyboard shrinks the log, and a parked reader stays at its tail", () => {
	const milo = log()
	milo.grow(5000) // the chat opens at its tail, pinned
	// The keyboard opens: the activity is padded by the IME inset, so the log's
	// own box shrinks — a layout change, and then the browser's own
	// bring-the-field-into-view.
	milo.node.clientHeight -= 300
	milo.keyboard() // the composer's focus event
	assert.equal(milo.node.scrollTop, milo.tail(), "the tail, re-pinned across the shrink")
	// The browser's own scroll arrives inside the keyboard's window, so it is not
	// a hand — a re-layout re-pins a reader who is still pinned, where a hand
	// would have dropped `stick` and left them 260px from the tail.
	milo.movedTo(milo.tail() - 260)
	assert.equal(milo.node.scrollTop, milo.tail() - 260, "the browser moved the log")
	milo.viewport() // the inset settles
	assert.equal(milo.node.scrollTop, milo.tail(), "back at the tail — the scroll was no hand")
})

test("a keyboard change does not drag a reader out of the history", () => {
	const milo = log()
	milo.grow(5000)
	milo.hand("wheel")
	milo.movedTo(1000) // reading the history
	milo.node.clientHeight -= 300
	milo.keyboard()
	milo.viewport()
	assert.equal(milo.node.scrollTop, 1000, "their place, not the tail")
})
