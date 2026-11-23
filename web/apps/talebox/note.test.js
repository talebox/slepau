/**
 * **A note that is taller than the room** (`docs/vidni.md` §7.12): the cell for
 * "does it scroll, how far, and how long", and the cell for where it is at a
 * given frame. The reader's own numbers — the reading rate, the hold at the
 * end — live in `note.js`; the pixels are `Note.svelte`.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { READING_PX_S, crawl_at, scroll_of } from "./note.js"

test("a note shorter than the room sits still; a taller one crawls", () => {
	// a short note: no scroll, no timer, nothing to do
	assert.deepEqual(scroll_of({ content: 400, room: 900 }), { scroll: false, distance: 0, ms: 0 })
	assert.deepEqual(scroll_of({ content: 900, room: 900 }), { scroll: false, distance: 0, ms: 0 })
	// a taller one moves the difference, at the reading rate
	const plan = scroll_of({ content: 1_220, room: 900 })
	assert.deepEqual(plan, { scroll: true, distance: 320, ms: Math.round((320 / READING_PX_S) * 1000) })
	assert.equal(READING_PX_S, 32)
	// the rate is the caller's, and a nonsense rate falls back to the reading one
	assert.equal(scroll_of({ content: 1_000, room: 900, rate: 50 }).ms, 2_000)
	assert.equal(scroll_of({ content: 1_000, room: 900, rate: 0 }).ms, scroll_of({ content: 1_000, room: 900 }).ms)
	// a box that has not been measured yet scrolls nothing
	assert.equal(scroll_of({}).scroll, false)
	assert.equal(scroll_of({ content: -5, room: 900 }).scroll, false)
})

test("the crawl moves down over time and stops at the end", () => {
	const plan = scroll_of({ content: 1_000, room: 600 }) // 400 px at 32 px/s = 12.5 s
	assert.equal(plan.distance, 400)
	assert.equal(plan.ms, 12_500)
	// a frame in, a fraction of the way; the last line is the end
	assert.equal(crawl_at(plan, 0), 0)
	assert.equal(crawl_at(plan, plan.ms / 2), 200)
	assert.equal(crawl_at(plan, plan.ms), 400)
	// a late frame holds rather than running past the last line
	assert.equal(crawl_at(plan, plan.ms * 3), 400)
	// a note that does not scroll is at the top whatever the clock says
	assert.equal(crawl_at({ scroll: false, distance: 0, ms: 0 }, 5_000), 0)
	assert.equal(crawl_at(null, 5_000), 0)
})
