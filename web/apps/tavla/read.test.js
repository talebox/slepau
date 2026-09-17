/**
 * Marking read, held without a browser (`lib/read.js`): the in-front question
 * (`docs/tavla.md` §5 — the app's own visible-and-focused notion), and the
 * debounced watermark the scene writes. The clock is hand-wound, so a test
 * says exactly what happened when.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { create_marks, in_front, MARK_DELAY } from "./lib/read.js"

/** Let the write promise (and its failure path) settle. */
const settle = () => new Promise((resolve) => setTimeout(resolve, 0))

/** A hand-wound clock: `set` collects the callback, `wind()` runs whatever is
 *  waiting, `waiting()` says how many timers there are. */
function clock() {
	let next = 0
	const timers = new Map()
	return {
		set: (fn) => {
			timers.set(++next, fn)
			return next
		},
		clear: (id) => timers.delete(id),
		wind: () => {
			const all = [...timers]
			timers.clear()
			for (const [, fn] of all) fn()
		},
		waiting: () => timers.size,
	}
}

/** A fake `/seen`: what was written, and whether it lands. */
function box({ fails = false } = {}) {
	const written = []
	return {
		written,
		post: (id, node) => {
			if (fails) return Promise.reject("offline")
			written.push([id, node])
			return Promise.resolve()
		},
	}
}

// ── In front is visible and focused ────────────────────────────────────
test("in front is the app's own notion: the window is visible and focused", () => {
	const page = (hidden, focus) => ({ hidden, hasFocus: () => focus })
	assert.ok(in_front(page(false, true)))
	assert.ok(!in_front(page(true, true)), "a hidden tab is not in front")
	assert.ok(!in_front(page(false, false)), "an unfocused window is not in front")
	assert.ok(!in_front(page(true, false)))
	// A page that cannot answer about focus (a test, an ancient browser) is
	// judged by visibility alone.
	assert.ok(in_front({ hidden: false }))
	assert.ok(!in_front({ hidden: true }))
	// No page at all: nothing is in front.
	assert.ok(!in_front(null))
})

// ── The mark: debounced, newest wins, flushed on the way out ───────────
test("a mark waits, and writes the newest node once — a turn's pings cost one write", async () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	// The scene's own cadence: every rendered view marks, ~4/s while an answer
	// streams.
	marks.mark("c1", "n1")
	marks.mark("c1", "n2")
	marks.mark("c1", "n3")
	assert.equal(c.waiting(), 1, "one timer, however many renders")
	assert.deepEqual(b.written, [], "nothing yet")
	c.wind()
	await settle()
	assert.deepEqual(b.written, [["c1", "n3"]], "the newest node, once")
	assert.deepEqual([...marks.pending()], [], "and nothing left held")
})

test("the way out writes what is owed, and a flush with nothing owed writes nothing", async () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	// A room marked and left before the debounce fired: its mark goes now.
	marks.mark("c1", "n1")
	marks.flush("c1")
	await settle()
	assert.deepEqual(b.written, [["c1", "n1"]])
	assert.equal(c.waiting(), 0, "the timer went with the write")
	// Nothing owed for a room: no write, and not an empty POST either.
	marks.flush("c1")
	marks.flush("c3")
	await settle()
	assert.deepEqual(b.written, [["c1", "n1"]])
	// Two rooms still owed — the one being left and the one just opened: the
	// way out writes both, and neither mark is a lie (both were rendered).
	marks.mark("c1", "n2")
	marks.mark("c2", "n9")
	marks.flush()
	await settle()
	assert.deepEqual(b.written, [
		["c1", "n1"],
		["c1", "n2"],
		["c2", "n9"],
	])
})

test("a write that failed keeps its mark, and the next one tries again", async () => {
	const c = clock()
	let ok = false
	const written = []
	const marks = create_marks({
		post: (id, node) => {
			if (!ok) return Promise.reject("offline")
			written.push([id, node])
			return Promise.resolve()
		},
		set: c.set,
		clear: c.clear,
	})
	marks.mark("c1", "n1")
	c.wind()
	await settle()
	assert.deepEqual(written, [], "it did not land")
	assert.deepEqual([...marks.pending()], [["c1", "n1"]], "a dot that stays is honest")
	// The next rendered node (or the way out) writes the newest one.
	ok = true
	marks.mark("c1", "n2")
	c.wind()
	await settle()
	assert.deepEqual(written, [["c1", "n2"]])
	// …and the stale one is not written after it.
	assert.deepEqual([...marks.pending()], [])
})

test("a node the box already took is not written twice — an idle ping costs nothing", async () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	marks.mark("c1", "n1")
	c.wind()
	await settle()
	assert.deepEqual(b.written, [["c1", "n1"]])
	// The same node again — a ping for a title, a resume from the cache, the
	// same head re-rendered — is nothing to say.
	marks.mark("c1", "n1")
	assert.equal(c.waiting(), 0, "not even a timer")
	marks.flush("c1")
	await settle()
	assert.deepEqual(b.written, [["c1", "n1"]])
	// A newer node is a new mark, and so is an older one after it (the box
	// takes what advances its own place; our job is to say what was rendered).
	marks.mark("c1", "n2")
	c.wind()
	await settle()
	assert.deepEqual(b.written, [["c1", "n1"], ["c1", "n2"]])
	marks.mark("c1", "n1")
	c.wind()
	await settle()
	assert.deepEqual(b.written, [["c1", "n1"], ["c1", "n2"], ["c1", "n1"]])
})

test("nothing to mark is no timer, and the delay is the second §5 names", () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	marks.mark("", "n1")
	marks.mark("c1", "")
	marks.mark(null, null)
	assert.equal(c.waiting(), 0)
	assert.equal(MARK_DELAY, 1000)
})
