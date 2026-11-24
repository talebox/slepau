/**
 * **A note that is taller than the room** (`docs/vidni.md` §7.12): the cell for
 * "does it scroll, how far, and how long", and the cell for where it is at a
 * given frame. The reader's own numbers — the reading rate, the hold at the
 * end — live in `note.js`; the pixels are `Note.svelte`.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { HOLD_MS, READING_PX_S, crawl_at, crawling, scroll_of } from "./note.js"

test("a note shorter than the room sits still; a taller one crawls", () => {
	// a short note: no scroll, no timer, nothing to do
	assert.deepEqual(scroll_of({ content: 400, room: 900 }), { scroll: false, distance: 0, ms: 0 })
	assert.deepEqual(scroll_of({ content: 900, room: 900 }), { scroll: false, distance: 0, ms: 0 })
	// a taller one moves the difference, at the reading rate
	const plan = scroll_of({ content: 1_220, room: 900 })
	assert.deepEqual(plan, { scroll: true, distance: 320, ms: Math.round((320 / READING_PX_S) * 1000) })
	assert.equal(READING_PX_S, 40)
	// the rate is the caller's, and a nonsense rate falls back to the reading one
	assert.equal(scroll_of({ content: 1_000, room: 900, rate: 50 }).ms, 2_000)
	assert.equal(scroll_of({ content: 1_000, room: 900, rate: 0 }).ms, scroll_of({ content: 1_000, room: 900 }).ms)
	// a box that has not been measured yet scrolls nothing
	assert.equal(scroll_of({}).scroll, false)
	assert.equal(scroll_of({ content: -5, room: 900 }).scroll, false)
})

test("the crawl goes down, holds at the last line, jumps to the top and holds, then again", () => {
	const plan = scroll_of({ content: 1_000, room: 600 }) // 400 px at 40 px/s = 10 s
	assert.equal(plan.distance, 400)
	assert.equal(plan.ms, 10_000)
	assert.equal(HOLD_MS, 10_000)
	// a frame in, a fraction of the way; the last line is the end
	assert.equal(crawl_at(plan, 0), 0)
	assert.equal(crawl_at(plan, plan.ms / 2), 200)
	assert.equal(crawl_at(plan, plan.ms), 400)
	// **the end holds for HOLD_MS**, not a frame more
	assert.equal(crawl_at(plan, plan.ms + HOLD_MS - 1), 400)
	// then the wall jumps to the top and holds there (the owner, 2026-11-26)
	assert.equal(crawl_at(plan, plan.ms + HOLD_MS), 0)
	assert.equal(crawl_at(plan, plan.ms + 2 * HOLD_MS - 1), 0)
	// and the next cycle is scrolling again from the top
	const cycle = plan.ms + 2 * HOLD_MS
	assert.equal(crawl_at(plan, cycle), 0)
	assert.equal(crawl_at(plan, cycle + plan.ms / 2), 200)
	// a late frame in the crawl still clamps at the last line, never past it
	const late = crawl_at(plan, cycle * 4 + plan.ms - 1)
	assert.ok(late <= plan.distance && late > plan.distance - 1, `late frame was ${late}`)
	// a note that does not scroll is at the top whatever the clock says
	assert.equal(crawl_at({ scroll: false, distance: 0, ms: 0 }, 5_000), 0)
	assert.equal(crawl_at(null, 5_000), 0)
})

/**
 * **The crawl runs only while nothing has taken the note from it** — the owner,
 * 2026-11-28: *"turn off auto scroll on notes when on a touchscreen enabled
 * device and the user is actively controlling the scroll"*. One cell for the
 * question, and one for the surface's reach (a rule that only exists in a
 * comment is the failure the house's source cells prevent).
 */
test("a hand on the note owns the scroll; a note that fits and a cut never crawl", () => {
	const plan = scroll_of({ content: 1_000, room: 600 })
	assert.equal(crawling(plan), true)
	// a body that fits has nothing to move, and `held` cannot invent one
	assert.equal(crawling(scroll_of({ content: 400, room: 900 })), false)
	assert.equal(crawling(scroll_of({ content: 400, room: 900 }), { held: true }), false)
	// reduced motion is a cut, not a slower crawl
	assert.equal(crawling(plan, { still: true }), false)
	// **a finger on the wall wins**
	assert.equal(crawling(plan, { held: true }), false, "the hand owns the scroll")
	assert.equal(crawling(plan, { still: true, held: true }), false)
	// nothing measured yet is nothing to run
	assert.equal(crawling(undefined), false)
	assert.equal(crawling({ scroll: false, distance: 0, ms: 0 }), false)
})

test("the room's note yields its own scroll to a finger, and comes back from there", () => {
	const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8")
	const NOTE = read("./Note.svelte")
	// the crawl asks the one question, not a second copy of it
	assert.match(NOTE, /if \(!crawling\(plan, \{ still, held \}\)\)/)
	assert.match(NOTE, /import \{[^}]*\bcrawling\b[^}]*\} from "\.\/note\.js"/)
	// the hold the resume waits is the room's own, so it must be imported, not assumed
	assert.match(NOTE, /import \{[^}]*\bHOLD_MS\b[^}]*\} from "\.\/note\.js"/)
	// **a finger can be here**: the body is a real scroll box only where the CSS
	// says a finger can be, so a mouse-only wall keeps `overflow: hidden`
	assert.match(NOTE, /@media \(any-pointer: coarse\) \{[\s\S]*?\.note\.scrolling \.body \{[\s\S]*?overflow-y: auto/)
	assert.match(NOTE, /touch-action: pan-y/)
	assert.match(NOTE, /scrollbar-width: none/)
	// the take is wired to the pointer and the wheel, and gated on a finger
	assert.match(NOTE, /on:pointerdown=\{take\}/)
	assert.match(NOTE, /on:wheel=\{take\}/)
	assert.match(NOTE, /matchMedia\?\.\("\(any-pointer: coarse\)"\)/)
	assert.match(NOTE, /e\.pointerType !== "touch" && e\.pointerType !== "pen"/)
	// …and it resumes from where the person left it, after the room's own hold
	assert.match(NOTE, /\}, HOLD_MS\)/)
	assert.match(NOTE, /shift = Math\.min\(plan\.distance, Math\.max\(0, box\.scrollTop\)\)/)
	// a shot can tell who is moving the note
	assert.match(NOTE, /box\.dataset\.noteHand = held \? "1" : ""/)
})
