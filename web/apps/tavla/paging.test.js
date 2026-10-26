/**
 * **The seam's rules**, held bare (`lib/paging.js`).
 *
 * The log draws a page, not the conversation (`lib/messages.js`), so a reader
 * who keeps scrolling always reaches an edge of what is drawn. These cells pin
 * the two answers the log takes from here — **when a page grows** (one screen
 * from an edge, both ways, once per gesture) and **whether the device's own copy
 * can serve it** (the first tier: no box named) — because "a user shouldn't be
 * made to click anywhere to load messages" is exactly these rules holding with no
 * press in them.
 *
 * The last cell reads `store/views.js` as text, the way `messages.test.js` reads
 * its lines: the rule is only the app's if the store asks the *copy* before the
 * box, and the pin this feature owes is that a second walk over visited history
 * asks nothing.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { MOVE, SEAM, cached, seam } from "./lib/paging.js"
import { absorb, around, create_copy, drawn_of } from "./lib/messages.js"

/** One message, as a view carries it (narrowed to what these rules read). */
const msg = (node) => ({ node, role: "user", content: node, at: 1 })

/** A page: a stretch of keys, with the answer's own edges (`docs/tavla.md` §3). */
const page = (nodes, edges = {}) => ({
	seq: 1,
	messages: nodes.map(msg),
	pending: null,
	before: null,
	has_before: false,
	has_after: true,
	...edges,
})

/** A scroller showing `keys` in a pane `height` tall, standing `scroll` down a
 *  document `content` tall. */
const view = (keys, { scroll = 0, height = 800, content = 4000, more = {} } = {}) => ({
	keys,
	scroll,
	height,
	content,
	more: { up: true, down: true, ...more },
})

test("one screen ahead of an edge is the seam; the middle of the page is not", () => {
	// A page 4000px tall in an 800px pane: the top is 0, the bottom is 3200.
	const keys = ["a", "b", "c"]
	assert.equal(seam(view(keys, { scroll: 1600 })), null, "the middle of the page is not a seam")
	assert.equal(seam(view(keys, { scroll: 801 })), null, "a screen and a hair away is not one either")
	assert.deepEqual(seam(view(keys, { scroll: 700 })), { side: "up", key: "a", gap: 700 }, "within it, the top grows")
	assert.deepEqual(
		seam(view(keys, { scroll: 2500 })),
		{ side: "down", key: "c", gap: 700 },
		"and the bottom is the bottom's own key",
	)
})

test("every row of the page is a seam the reader can reach, both ways", () => {
	// Which key the page grows around: the row at that edge, so the log can hold
	// it where the eye left it (`lib/autoscroll.js::hold_place`).
	assert.equal(SEAM, 1, "one screen of lead")
	assert.deepEqual(seam(view(["first", "…", "last"], { scroll: 0 })).key, "first")
	assert.deepEqual(seam(view(["first", "…", "last"], { scroll: 3200 })).key, "last")
})

test("nothing lies beyond an edge, nothing grows", () => {
	const keys = ["a", "b"]
	assert.equal(seam(view(keys, { scroll: 0, more: { up: false } })), null, "the read starts here")
	assert.equal(seam(view(keys, { scroll: 3200, more: { down: false } })), null, "the tail is here")
})

test("the nearer edge is answered first — a page shorter than the pane is near both", () => {
	// 800px of content in an 800px pane: scroll 0 and 800 - 0 - 800 = 0.
	const keys = ["a", "b"]
	const short = view(keys, { scroll: 0, content: 800, more: { down: false } })
	assert.equal(seam(short).side, "up", "at the very top, history above is what is asked for")
	// …and because the page does not yet reach the pane's floor, the same standstill
	// is *not* exhausted: it keeps filling until the log overflows (a chat smaller
	// than its window opens whole) — otherwise there is nowhere for a reader to move.
	assert.equal(seam({ ...short, filled: { up: 0 } }).side, "up", "a pane it does not fill yet")
	assert.equal(
		seam({ ...short, content: 4000, filled: { up: 0 } }),
		null,
		"…and once it overflows, the standstill is the reader's again",
	)
})

test("a page that grew under a standstill does not walk the history by itself", () => {
	const keys = ["a", "b"]
	// The reader has not moved since the top grew: no second ask, however tall the
	// page is (the shortest pages are the ones a runaway would walk).
	const still = view(keys, { scroll: 0, content: 4000, more: { down: false } })
	assert.equal(seam({ ...still, filled: { up: 0 } }), null)
	// A quarter of a screen of their own movement re-arms it.
	const moved = { ...still, scroll: 800 * MOVE }
	assert.equal(seam({ ...moved, filled: { up: 0 } }).side, "up")
})

test("an empty page, or a pane with no height, is nothing to grow", () => {
	assert.equal(seam(view([])), null)
	assert.equal(seam(view(["a"], { height: 0 })), null)
	assert.equal(seam({ ...view(["a"]), keys: undefined }), null)
})

test("the device's own copy serves the row past the edge, and the box is not asked", () => {
	// A page the reader walked before: the copy holds the run `x..h`, and the drawn
	// page ends at `h` (or starts at `x`). Growing onto `g`/`i` is a slide of the
	// address — `store/views.js::grow_window` answers it without a read.
	const copy = absorb(create_copy(), page(["x", "a", "b", "c", "d", "e", "f", "g", "h"], { has_before: true }))
	assert.equal(cached(copy, "h", "down"), false, "the copy's own run ends at h — only the box knows below")
	assert.equal(cached(copy, "x", "up"), false, "…and above x")
	assert.equal(cached(copy, "a", "up"), true, "rows above a are already here")
	assert.equal(cached(copy, "g", "down"), true, "rows below g are already here")
	// A key the copy does not hold at all is the box's, always (= "not here").
	assert.equal(cached(copy, "nope", "up"), false)
	assert.equal(cached(null, "a", "up"), false, "a device that has read nothing asks")
})

test("a page that slides onto rows the copy holds draws them, and asks nothing", () => {
	// One answer vouched for `k0…k119`; the log is drawing a page around `k50`. The
	// reader comes within a screen of either edge and the page slides onto its own
	// neighbours — `around` re-slices the copy, so what the log draws after the
	// slide is fifty *real* messages (`drawn_of` keeps only keys with a message).
	const keys = Array.from({ length: 120 }, (_, i) => `k${i}`)
	const copy = absorb(create_copy(), page(keys, { has_before: true, has_after: true }))
	const drawn = drawn_of([], copy, "k50", 50).map((m) => m.node)
	assert.equal(drawn.length, 50, "a screenful, and every row a message")
	assert.equal(drawn[0], "k26", "centred on the key the log stands on")
	assert.equal(drawn[drawn.length - 1], "k75")
	assert.equal(cached(copy, drawn[0], "up"), true, "the row above the top is already here")
	assert.equal(cached(copy, drawn[drawn.length - 1], "down"), true, "and the row below the bottom")
	// Sliding the address one page down draws the next page, still from the copy.
	const slid = drawn_of([], copy, drawn[drawn.length - 1], 50).map((m) => m.node)
	assert.equal(slid[24], drawn[drawn.length - 1], "the edge row the eye was on is the new centre")
	assert.equal(slid[0], "k51", "a page further down, still from the copy alone")
	assert.equal(slid[slid.length - 1], "k100", "…and its own bottom is a page lower")
})

test("the store asks the copy before the box, and the log's growth is not a press", () => {
	const store = readFileSync(new URL("./store/views.js", import.meta.url), "utf8")
	const grow = store.slice(store.indexOf("export async function grow_window"))
	const body = grow.slice(0, grow.indexOf("\n}"))
	assert.match(body, /cached\(/, "the first tier is the device's own copy")
	assert.ok(body.indexOf("cached(") < body.indexOf("open_around("), "…and the box only when the copy cannot")
	// No control is part of the loading path: the log grows its page from its own
	// scroll (`check_seams`) and draws a shape while a page is really in flight.
	const log = readFileSync(new URL("./Log.svelte", import.meta.url), "utf8")
	assert.doesNotMatch(log, /Earlier messages/, "the press that loaded the page above is gone")
	assert.match(log, /on:scroll=\{on_scroll\}/, "the log reads its own scroll…")
	assert.match(log, /function check_seams\(\)/, "…and that is what grows the page")
	assert.match(log, /class="seam up"/, "a page in flight is a shape, not a button")
})
