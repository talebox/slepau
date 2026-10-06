/**
 * Marking the notes read, held without a browser (`read.js`): the in-front
 * question (`docs/notes.md`, "What is new for me" — the app's own
 * visible-and-focused notion), **what a drawn list marks** (`read_place`: the
 * newest note drawn, never the box's newest), and the debounced single place
 * the scene writes. The clock is hand-wound, so a test says exactly what
 * happened when.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { create_marks, in_front, MARK_DELAY, read_place } from "./read.js"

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

/** A fake `/chunk/mark`: what was written, and whether it lands. */
function box({ fails = false } = {}) {
	const written = []
	return {
		written,
		post: (place) => {
			if (fails) return Promise.reject("offline")
			written.push(place)
			return Promise.resolve()
		},
	}
}

/** One note as `views/notes` draws it. */
const note = (id, modified) => ({ id, modified })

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

// ── What a read is a read of ───────────────────────────────────────────
test("the mark is the newest note drawn, and nothing when nothing was drawn", () => {
	// The list is newest-first, so the newest row drawn is the newest second
	// the member has seen — the high-water `place` the box's `since` names.
	assert.equal(read_place([note("c", 300), note("b", 200)]), 300)
	assert.equal(read_place([note("b", 200)]), 200, "a shorter slice is a shorter place")
	assert.equal(read_place([]), null, "nothing drawn, nothing marked")
	assert.equal(read_place(null), null)
	assert.equal(read_place("nope"), null)
	// A place nobody can read is not a place this device writes.
	assert.equal(read_place([{ id: "a" }, note("b", 5)]), 5)
	assert.equal(read_place([{ id: "a", modified: "nope" }]), null)
	// The newest wins wherever it stands (the list is the box's order, not
	// this function's trust).
	assert.equal(read_place([note("a", 1), note("c", 900), note("b", 2)]), 900)
})

// ── The place: debounced, highest wins, flushed on the way out ─────────
test("a place waits, and writes once — a scroll that draws a page costs one write", async () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	marks.mark(100)
	marks.mark(200)
	marks.mark(300)
	assert.equal(c.waiting(), 1, "one timer, however many draws")
	assert.deepEqual(b.written, [], "nothing yet")
	c.wind()
	await settle()
	assert.deepEqual(b.written, [300], "the newest place, once")
	assert.equal(marks.pending(), null, "and nothing left held")
})

test("the way out writes what is owed, and a flush with nothing owed writes nothing", async () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	// A list drawn and left before the debounce fired: its place goes now.
	marks.mark(100)
	marks.flush()
	await settle()
	assert.deepEqual(b.written, [100])
	assert.equal(c.waiting(), 0, "the timer went with the write")
	// Nothing owed: no write, and not an empty POST either.
	marks.flush()
	await settle()
	assert.deepEqual(b.written, [100])
})

test("a write that failed keeps its place, and the next one tries again", async () => {
	const c = clock()
	let ok = false
	const written = []
	const marks = create_marks({
		post: (place) => {
			if (!ok) return Promise.reject("offline")
			written.push(place)
			return Promise.resolve()
		},
		set: c.set,
		clear: c.clear,
	})
	marks.mark(100)
	c.wind()
	await settle()
	assert.deepEqual(written, [], "it did not land")
	assert.equal(marks.pending(), 100, "a gear that stays bold is honest")
	// The next draw (or the way out) writes the highest place owed.
	ok = true
	marks.mark(200)
	c.wind()
	await settle()
	assert.deepEqual(written, [200])
	assert.equal(marks.pending(), null)
})

test("the place only ever rises, and one already taken is not written twice", async () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	marks.mark(300)
	c.wind()
	await settle()
	assert.deepEqual(b.written, [300])
	// The same place again — a re-render, a resize, a resume — is nothing to
	// say, and not even a timer.
	marks.mark(300)
	assert.equal(c.waiting(), 0)
	// A lower place is a no-op: a note deleted under the member must not pull
	// the mark backwards (the box refuses a rewind; this side never sends one).
	marks.mark(100)
	assert.equal(c.waiting(), 0)
	marks.flush()
	await settle()
	assert.deepEqual(b.written, [300])
	// A higher place is a new mark.
	marks.mark(400)
	c.wind()
	await settle()
	assert.deepEqual(b.written, [300, 400])
})

test("nothing to mark is no timer, and the delay is the second the doc names", () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	marks.mark(null)
	marks.mark(undefined)
	assert.equal(c.waiting(), 0)
	assert.equal(MARK_DELAY, 1000)
})

// ── The wiring: where the mark is written, and why there ───────────────
test("the notes page marks the newest row it drew, and only while in front", () => {
	const page = readFileSync(new URL("./pages/Notes.svelte", import.meta.url), "utf8")
	// The scene rides the page that draws `views/notes` — the one place the
	// member is actually looking at the notes.
	assert.match(
		page,
		/\$: if \(front\) marks\.mark\(read_place\(chunks_slice\)\)/,
		"the drawn slice, gated by front"
	)
	assert.match(page, /let front = in_front\(\)/, "front is read, never assumed")
	// The two moments the page has to hear about: the window losing or
	// regaining focus, and the tab going away.
	assert.match(page, /on:focus=\{sync_front\} on:blur=\{sync_front\}/)
	assert.match(page, /<svelte:document on:visibilitychange=\{sync_front\} \/>/)
	// Leaving the notes spends the mark rather than losing the rows drawn.
	assert.match(page, /onDestroy\(\(\) => marks\.flush\(\)\)/)
})

test("a ping for the member's own mark re-asks it, and never ticks the gear", () => {
	// The box pings `views/mark` at the member's own devices when their place
	// moves elsewhere (`slepau/chunk/src/ends.rs::mark_post`). The page re-asks
	// the held view — the same road tavla's `on_message` takes for any ping —
	// and the ping is declared quiet, because a read is not a save.
	const store = readFileSync(new URL("./store.js", import.meta.url), "utf8")
	assert.match(store, /this\.maybe_request_update\(m\.resource\)/)
	assert.match(store, /this\.quiet_resources = \["views\/mark"\]/)
})

test("the one way out is the door tavla's own read already takes", () => {
	const store = readFileSync(new URL("./store.js", import.meta.url), "utf8")
	assert.match(
		store,
		/fetchJson\("\/chunk\/mark", \{ body: \{ place \}, quiet: true \}\)/,
		"a read rides `quiet`, so it never ticks the gear"
	)
	// **One reading**: home's gear and the island's surface take chunk's news
	// from `unread$`, folded by the one seam, so they cannot disagree.
	assert.match(store, /export const unread\$ = derived\(\[notes\$, mark\$\]/)
	assert.match(store, /any_unread\(\$notes, \$mark\?\.place \?\? null\)/)
})
