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
import { PAGE, absorb, around, create_copy, drawn_of, holds_tail } from "./lib/messages.js"
import { park_shift } from "./lib/autoscroll.js"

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

// ── the walk down ────────────────────────────────────────────────
//
// The owner's report (2026-11-02, Firefox): *a short chat is fine, but
// scrolling up a long chat loads older messages no problem; scrolling back
// down to the newest — once you scroll to the very very end it snaps the
// scroll back up and this becomes a never-ending loop where the scroll can
// never reach the bottom.* The cells below walk that road in the model the
// log actually runs on — `seam`, `cached`, `absorb`, `around`, `drawn_of`,
// `holds_tail`, `park_shift` — with rows whose heights are not uniform, because
// the log holds the eye by real boxes (`lib/autoscroll.js::place_of`) and a
// fold of 24 one-liners for 25 long answers is not the same height both ways.

/** A row's height by its shape — a one-liner, a paragraph, a long answer, a
 *  code block, a picture, a table, twice over: never one uniform row. */
const HEIGHTS = [44, 120, 300, 420, 96, 520, 200, 64, 160, 40]
const row_height = (i) => HEIGHTS[(i * 7 + Math.floor(i / 5)) % HEIGHTS.length]

/** Where every row of `list` stands in the log's content, and how tall the
 *  content is — the numbers `hold_place` and `park_shift` are made of. */
function places(list, height) {
	const at = new Map()
	let y = 0
	for (const m of list) {
		at.set(m.node, y)
		y += height.get(m.node)
	}
	return { at, total: y }
}

/** The box's page around `key`, the way `view.rs::project_window` shapes it:
 *  half a limit above the key, the anchor, then as many rows below as the
 *  limit holds — clamped at the path's ends. (`lib/messages.js::around`
 *  centres on the key one row the other way, which is the real app's own
 *  one-row disagreement and part of what a walk has to survive.) */
function window_of(keys, key, limit = PAGE) {
	const at = keys.indexOf(key)
	const start = Math.max(0, at - Math.floor(limit / 2))
	const end = Math.min(keys.length, start + limit)
	return {
		seq: 1,
		messages: keys.slice(start, end).map(msg),
		before: start > 0 ? msg(keys[start - 1]) : null,
		has_before: start > 0,
		has_after: end < keys.length,
	}
}

/** The transcript the subscription asked for (`{limit: PAGE}`): the newest
 *  page, and it holds the tail (`has_after` false). */
function tail_of(keys) {
	return {
		seq: 1,
		messages: keys.slice(-PAGE).map(msg),
		before: msg(keys[keys.length - PAGE - 1]),
		has_before: true,
		has_after: false,
	}
}

/**
 * **A log walked** — the drawn page, the copy behind it, the transcript, and a
 * scroller clamped the way a browser clamps one. `wheel` is one gesture, up
 * (`-`) or down (`+`), and every number comes from the app's own doors.
 *
 * What it records is what the eye would see: for every drawing change (a page
 * growing either way, and the window closing at the tail) the row the eye was
 * on and how far it moved on screen; the deepest row reached; and how many
 * times the window closed. `view` is only ever an answer that **holds the
 * tail** — `store/views.js::on_view`'s rule, through the same
 * `lib/messages.js::holds_tail` the store asks.
 */
function walk({ rows = 300, wheel = 300, pane = 800, history = true } = {}) {
	const keys = Array.from({ length: rows }, (_, i) => `k${i}`)
	const height = new Map(keys.map((k, i) => [k, row_height(i)]))
	let copy = absorb(create_copy(), tail_of(keys))
	let view = tail_of(keys)
	let anchor = null
	let drawn = drawn_of(view.messages, copy, anchor)
	let geo = places(drawn, height)
	let scroll = geo.total - pane
	const filled = {}
	const out = { reached: false, closes: 0, moves: [], back: 0, seen: new Set(drawn.map((m) => m.node)) }
	const idx = (key) => (key ? keys.indexOf(key) : -1)
	/** The first row the pane's top edge cuts, and where it stands on screen. */
	const eye = () => {
		for (const m of drawn) {
			if (geo.at.get(m.node) + height.get(m.node) > scroll + 1)
				return { key: m.node, y: geo.at.get(m.node) - scroll }
		}
		return null
	}
	const more = () => {
		const win = anchor ? around(copy, anchor) : null
		return win
			? { up: win.has_before, down: win.has_after }
			: { up: !!view.has_before, down: !!view.has_after }
	}
	/** Did the row the eye was on (measured just before a drawing change) move
	 *  on screen? `null` when that row is no longer drawn. */
	const moved = (stood) => {
		if (!stood) return null
		const at = geo.at.get(stood.key)
		if (at === undefined) return null
		return at - scroll - stood.y
	}

	function gesture(by) {
		const before = eye()
		scroll = Math.max(0, Math.min(geo.total - pane, scroll + by))
		// **The eye as it stands when the content changes** — after this hand's
		// own movement, so the wheel is never mistaken for a growth.
		const stood = eye()
		// **The tail is a state** (`Log.svelte::check_seams`): a window that holds
		// the tail, at the bottom, closes — once — and the log is the tail again,
		// landed on it (`lib/autoscroll.js`: the unparked log goes to its tail).
		if (anchor !== null && !more().down && geo.total - scroll - pane <= 1) {
			out.closes++
			anchor = null
			drawn = drawn_of(view.messages, copy, anchor)
			geo = places(drawn, height)
			scroll = geo.total - pane
			const still = eye()
			out.moves.push({ side: "close", key: still?.key ?? null, moved: moved(stood) })
			if (drawn.length && drawn[drawn.length - 1].node === keys[rows - 1]) out.reached = true
			if (by > 0 && still && idx(still.key) < idx(before?.key)) out.back++
			return
		}
		const step = seam(
			{ keys: drawn.map((m) => m.node), scroll, height: pane, content: geo.total, more: more(), filled },
			{ seam: SEAM, move: MOVE },
		)
		if (!step) return
		if (!cached(copy, step.key, step.side, PAGE)) {
			const answer = window_of(keys, step.key)
			copy = absorb(copy, answer)
			// The store's rule, and the bug's whole cause: the socket hands a page
			// to the conversation's own subscription, so without this guard the
			// transcript *becomes* the page and the close at the bottom draws
			// history. With it, a page is only ever the window's material.
			if (holds_tail(answer)) view = answer
		}
		const held = geo.at.get(step.key)
		anchor = step.key
		drawn = drawn_of(view.messages, copy, anchor)
		geo = places(drawn, height)
		const at = geo.at.get(step.key)
		if (held === undefined || at === undefined)
			throw new Error(`the held row ${step.key} is not drawn before and after a ${step.side} growth`)
		// The browser's own clamp: a write cannot stand past the content's end.
		scroll = Math.max(0, Math.min(park_shift(scroll, held, at), geo.total - pane))
		filled[step.side] = scroll
		for (const m of drawn) out.seen.add(m.node)
		const after = eye()
		out.moves.push({ side: step.side, key: step.key, moved: moved(stood) })
		if (by > 0 && after && before && idx(after.key) < idx(before.key)) out.back++
	}

	// Up into history — the walk that already works, and the one that puts the
	// copy on the rows the walk down comes back through.
	if (history) for (let i = 0; i < 400 && idx(drawn[0]?.node) > 0; i++) gesture(-wheel)
	const up = { first: idx(drawn[0]?.node), moves: out.moves.length }
	// And back down to the newest — the walk the owner reported.
	for (let i = 0; i < 400 && !out.reached; i++) gesture(wheel)
	return { ...out, up, drawn: drawn.length, rows }
}

test("the walk down holds the eye, and arrives at the tail", () => {
	for (const wheel of [200, 300, 500]) {
		const log = walk({ wheel })
		const where = `wheel ${wheel}`
		assert.equal(log.up.first, 0, `${where}: the up walk reaches the start of the history`)
		assert.equal(log.reached, true, `${where}: the walk down arrives at the newest message`)
		assert.equal(log.closes, 1, `${where}: the window closes once at the tail, not once per approach`)
		assert.equal(log.seen.size, log.rows, `${where}: every row of the history was drawn on the way`)
		assert.equal(log.back, 0, `${where}: the eye never went back up the history while the hand went down`)
		const shifted = log.moves.filter((m) => m.moved !== null && Math.abs(m.moved) > 2)
		assert.deepEqual(
			shifted,
			[],
			`${where}: no growth moved the row the eye was on ` +
				`(a page folds content above the eye, and the hold puts it back: ${JSON.stringify(shifted)})`,
		)
	}
})

test("a page read for the window is never the conversation's tail", () => {
	// **The cause, pinned bare.** A whole read and a page that reaches the newest
	// both hold the tail; a page that asks for more below (`has_after`) is history.
	const whole = page(["a"], { has_before: false, has_after: false })
	const at_the_tail = page(["a"], { has_before: true, has_after: false })
	const older = page(["a"], { has_before: true, has_after: true })
	assert.equal(holds_tail(whole), true, "a whole read holds the tail")
	assert.equal(holds_tail(at_the_tail), true, "…and so does a page that lands on it")
	assert.equal(holds_tail(older), false, "a page with the path going on below does not")
	assert.equal(holds_tail(null), true, "an answer with no edges at all reads as the whole view")
	// …and the store asks that before an answer may become the transcript: the
	// socket hands a page to the conversation's own subscription
	// (`common/stores/socket.ts`), so the guard is the app's to make.
	const store = readFileSync(new URL("./store/views.js", import.meta.url), "utf8")
	const on_view = store.slice(store.indexOf("export function on_view"))
	const body = on_view.slice(0, on_view.indexOf("\n}"))
	assert.match(body, /holds_tail\(/, "the door asks whether the answer holds the tail…")
	assert.ok(body.indexOf("holds_tail(") < body.indexOf("sync.view("), "…before it can be the view")
	assert.match(body, /absorb\(id, v\)/, "…and a page is still weighed into the copy")
})
