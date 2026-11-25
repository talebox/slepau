/**
 * **The screen's four presses, one table** (`docs/vidni.md` §7.2, §7.3) — the
 * pure decisions `@stores/press::press_act` makes, cell by cell: the owner's ten
 * seconds, a list's ends (never a ring), a film's own ±10 s, a still's silence,
 * and a detached hand's own element. The **behaviour** of the two roads that
 * press them is `room_press.test.js`'s; this file is the rule they share.
 *
 * **The bug the table exists for** (the owner, 2026-12-02): the bar's ⏮ had no
 * ten-second rule — it named the item before at 1:30 into a song as readily as
 * at 0:02 — while the room's ← restarted the song. One state, two answers, and
 * every cell below is one of them named for what it pins.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { bar_state, next_meant, press_act, prev_meant } from "./press.js"

/** a screen's state, with only what a case cares about: a bed on a two-item
 *  list, playing, forty seconds in */
const bed = (patch = {}) => ({
	at: "screen",
	transport: true,
	film: false,
	playing: true,
	position: 40,
	duration: 190,
	list: true,
	of: 2,
	index: 0,
	pin: false,
	...patch,
})

/** **the owner's ten seconds** — *"left goes to beginning of song except in
 *  first 10s in which case it goes to the previous song"*. Both ends of the
 *  boundary are pinned (`10.0` is `prev`, `10.001` is `start`), the way
 *  `stage.test.js` pins `left_of` itself. */
test("← inside the first ten seconds is the item before; past it, this song's 0:00", () => {
	const in_first = bed({ position: 2, index: 1 })
	assert.deepEqual(press_act(in_first, "prev"), { do: "skip", index: 0 }, "2 s in: the item before")
	assert.deepEqual(press_act({ ...in_first, position: 10 }, "prev"), { do: "skip", index: 0 }, "10.0 s is still inside")
	assert.deepEqual(
		press_act({ ...in_first, position: 10.001 }, "prev"),
		{ do: "start", channel: "bed" },
		"a millisecond past ten is this song's beginning",
	)
	assert.deepEqual(press_act({ ...in_first, position: 90 }, "prev"), { do: "start", channel: "bed" }, "1:30 in: this song")
	// **the first item's "before" is its own `0:00`** — a list is not a ring (§7.3)
	assert.deepEqual(press_act({ ...in_first, index: 0, position: 2 }, "prev"), { do: "start", channel: "bed" })
	assert.deepEqual(press_act({ ...in_first, index: 0, position: 90 }, "prev"), { do: "start", channel: "bed" })
})

/** **A picture over a playing bed changes nothing the bed's presses decide**
 *  (§7.3: a still is words, and the music keeps playing under it). This is the
 *  owner's own state — *"prev/next in the screen's sound over a picture"* — and
 *  its answer is the bed's, at both ends of the ten seconds. */
test("a picture over bed asks the bed's questions, and both ends of the rule are the bed's", () => {
	const still = bed({ position: 2, index: 1 })
	assert.deepEqual(press_act(still, "prev"), { do: "skip", index: 0 }, "2 s in: the item before")
	assert.deepEqual(press_act({ ...still, position: 90 }, "prev"), { do: "start", channel: "bed" }, "1:30 in: this song")
	// the transport is the bed's while the music plays under the picture — the
	// same object a bare bed answers
	for (const verb of ["toggle", "prev", "skip"])
		assert.deepEqual(press_act(still, verb), press_act(bed({ position: 2, index: 1 }), verb), verb)
	assert.deepEqual(press_act(still, "seek", { seconds: 30 }), { do: "seek", channel: "bed", position: 30 })
})

/** **Right is the session's next item, and a list is not a ring** (§7.9): the
 *  last item's ⏭ asks for nothing; a list this page has not resolved names no
 *  next item either; a bed with no list at all has only the +10 s left to mean
 *  (§7.3, `VidniTransport`'s own *Forward 10 seconds*). */
test("⏭ is the next item, nothing at the end, +10 s on a lone record, and nothing while the list is unknown", () => {
	assert.deepEqual(press_act(bed({ index: 0 }), "skip"), { do: "skip", index: 1 })
	assert.deepEqual(press_act(bed({ index: 1 }), "skip"), null, "the last item's next asks for nothing")
	assert.deepEqual(press_act(bed({ index: 1, of: 1 }), "skip"), null)
	assert.deepEqual(press_act(bed({ index: 0, of: 0 }), "skip"), null, "an unresolved list names no item to step to")
	assert.deepEqual(press_act(bed({ index: 0, list: false }), "skip"), { do: "seek", channel: "bed", position: 50 })
	assert.deepEqual(
		press_act(bed({ index: 0, list: false, position: 0 }), "skip"),
		{ do: "seek", channel: "bed", position: 10 },
		"a lone record: +10 s from where it is",
	)
})

/** **A pinned list may loop where a cast's stops** (§7.5) — `after_of`'s one
 *  flag, and the reason the fold asks the rule instead of doing `index + 1 >=
 *  of` arithmetic: a pinned item's last has a next, a cast's does not. */
test("a pinned list's last item is followed by its first; a cast's is the end", () => {
	assert.deepEqual(press_act(bed({ index: 1 }), "skip"), null, "a cast's last item: nothing follows")
	assert.deepEqual(press_act(bed({ index: 1, pin: true }), "skip"), { do: "skip", index: 0 }, "a pinned list loops")
	assert.deepEqual(press_act(bed({ index: 0, of: 3, pin: true }), "skip"), { do: "skip", index: 1 }, "the loop only changes the end")
})

/** **A film keeps its own ±10 s, and its ends are walls** (§7.3: a film's unit
 *  is a second, not a song). A paused/playing film's toggle is its own; a seek
 *  on a film is a relative step, because the film's clock is the element's. */
test("a film steps ±10 s, and a step at its own end asks for nothing", () => {
	const film = bed({ film: true, position: 40, duration: 100 })
	assert.deepEqual(press_act(film, "prev"), { do: "step", seconds: -10 })
	assert.deepEqual(press_act(film, "skip"), { do: "step", seconds: 10 })
	assert.deepEqual(press_act({ ...film, position: 0 }, "prev"), null, "the film's start is its own wall")
	assert.deepEqual(press_act({ ...film, position: 100 }, "skip"), null, "…and so is its end")
	assert.deepEqual(press_act({ ...film, duration: 0, position: 500 }, "skip"), { do: "step", seconds: 10 }, "a length nobody knows is no wall")
	assert.deepEqual(press_act(film, "toggle"), { do: "toggle", channel: "film" }, "the top channel owns play/pause")
	assert.deepEqual(press_act(film, "seek", { seconds: 70 }), { do: "step", seconds: 30 }, "a film's seek is a step")
	// **a film's ends are not a song's**: the ten-second rule is `left_of`'s and
	// never runs on a film — `prev` is −10 s at 1:30 too
	assert.deepEqual(press_act({ ...film, position: 90 }, "prev"), { do: "step", seconds: -10 })
})

/** **A still over a stopped room owns no clock and no transport** (§7.3) — the
 *  owner's *"i've only just put a picture on the screen"*: every press asks for
 *  nothing, because there is no element to move and no bed to name. */
test("a still over nothing, and a screen at its gear, press nothing at all", () => {
	const still = bed({ transport: false, list: false, of: 0, playing: false, position: 0, duration: 0 })
	for (const verb of ["toggle", "seek", "prev", "skip"])
		assert.equal(press_act(still, verb), null, verb)
	assert.equal(press_act(still, "seek", { seconds: 30 }), null)
})

/** **A detached hand keeps its own verbs** (§7.2): its element's play/pause and
 *  seek, its element's start for ←, and nothing for ⏭ — a palm's own sound has
 *  no next item. */
test("detached, the four presses are this hand's own element — and its ⏭ asks for nothing", () => {
	const hand = { at: "hand", transport: false, position: 42, duration: 200 }
	assert.deepEqual(press_act(hand, "toggle"), { do: "toggle", channel: "own" })
	assert.deepEqual(press_act(hand, "seek", { seconds: 10 }), { do: "seek", channel: "own", position: 10 })
	assert.deepEqual(press_act(hand, "prev"), { do: "start", channel: "own" }, "back is the record's start, never an item")
	assert.equal(press_act(hand, "skip"), null, "its own sound has no next")
})

/** **The control a surface draws is the press the fold would make** — the same
 *  rule, asked once (`@comps/SoundPill`'s `prev`/`skip`, rilti's `no_prev`/
 *  `no_next`). A lone record draws no ⏭ (its press is seconds, not an item), a
 *  film's ends draw none, and a still over nothing draws neither. */
test("what is drawn is what is pressed: ⏮ and ⏭ are the fold's own answers", () => {
	assert.equal(next_meant(bed({ index: 0 })), true, "a list mid-way has a next")
	assert.equal(next_meant(bed({ index: 1 })), false, "its last item does not")
	assert.equal(next_meant(bed({ index: 1, pin: true })), true, "a pinned list's last item does")
	assert.equal(next_meant(bed({ list: false })), false, "a lone record's ⏭ is seconds, and no bar draws it")
	assert.equal(next_meant(bed({ film: true, position: 40, duration: 100 })), true)
	assert.equal(next_meant(bed({ film: true, position: 100, duration: 100 })), false)
	assert.equal(next_meant(bed({ transport: false })), false)
	assert.equal(prev_meant(bed({ index: 0 })), true, "a list's first item still has its start")
	assert.equal(prev_meant(bed({ film: true, position: 0 })), false)
	assert.equal(prev_meant(bed({ transport: false })), false, "a still over nothing draws no ⏮")
	assert.equal(prev_meant({ at: "hand" }), true, "a detached hand's own sound always has its start")
})

/** **The bar's state is built from the bar** (§7.2, §7.13): a hand's reading of
 *  a screen is `at: "screen"`; its own element is `at: "hand"`; and a screen it
 *  is attached to but has no reading of (`landing`, `quiet`) is neither the
 *  palm's song nor a transport — every press asks for nothing. */
test("bar_state: the reading is a screen, the palm's own sound is a hand, and nothing landing is no press", () => {
	const reading = bar_state({
		pose: "bar",
		remote: true,
		transport: true,
		film: false,
		playing: true,
		position: 12,
		duration: 200,
		session: "album:Night Ferry",
		index: 2,
		of: 9,
		place: "3 of 9",
	})
	assert.deepEqual(reading, {
		at: "screen",
		transport: true,
		film: false,
		playing: true,
		position: 12,
		duration: 200,
		list: true,
		of: 9,
		index: 2,
		pin: false,
	})
	assert.equal(bar_state({ pose: "own" }).at, "hand", "no screen: the hand's own element")
	const landing = bar_state({ pose: "landing", remote: false, blank: true })
	assert.equal(landing.at, "screen", "attached with no reading is not the palm's song")
	assert.equal(press_act(landing, "toggle"), null, "…and there is nothing to press")
	assert.deepEqual(press_act(bar_state({ pose: "bar", remote: true, transport: true, film: true, playing: false }), "toggle"), {
		do: "toggle",
		channel: "film",
	})
})

/** **The whole table, one row per state** — the cells above, in the order a
 *  person meets them, so a state that loses its answer is one red line here.
 *  Each row is `[what it pins, state patch, verb, options, the answer]`. */
test("the table: one state per row, and the one answer each road gives it", () => {
	const rows = [
		["a bed only at 2 s: ← is the item before", { position: 2, index: 1 }, "prev", {}, { do: "skip", index: 0 }],
		["a bed only at 0:40: ← is this song", { position: 40, index: 1 }, "prev", {}, { do: "start", channel: "bed" }],
		["a picture over a playing bed at 2 s: the same answer", { position: 2, index: 1 }, "prev", {}, { do: "skip", index: 0 }],
		["a picture over a playing bed at 0:40: the same answer", { position: 40, index: 1 }, "prev", {}, { do: "start", channel: "bed" }],
		["a list's first item: 0:00, never a wrap", { position: 2, index: 0 }, "prev", {}, { do: "start", channel: "bed" }],
		["a list's last item: ⏭ asks for nothing", { position: 2, index: 1, of: 2 }, "skip", {}, null],
		["a pinned idle item's next: its first", { position: 2, index: 1, pin: true }, "skip", {}, { do: "skip", index: 0 }],
		["a film: −10 s", { film: true, position: 40, duration: 100 }, "prev", {}, { do: "step", seconds: -10 }],
		["a film: +10 s", { film: true, position: 40, duration: 100 }, "skip", {}, { do: "step", seconds: 10 }],
		["a film at its own start: no −10 s", { film: true, position: 0, duration: 100 }, "prev", {}, null],
		["a film at its own end: no +10 s", { film: true, position: 100, duration: 100 }, "skip", {}, null],
		["a still over a stopped room: no toggle", { transport: false }, "toggle", {}, null],
		["a still over a stopped room: no ⏮", { transport: false }, "prev", {}, null],
		["a still over a stopped room: no ⏭", { transport: false }, "skip", {}, null],
		["a list the bar has not resolved: no ⏭", { list: true, of: 0, index: 1 }, "skip", {}, null],
		["detached own sound: its own toggle", { at: "hand", transport: false }, "toggle", {}, { do: "toggle", channel: "own" }],
		["detached own sound: its own start", { at: "hand", transport: false }, "prev", {}, { do: "start", channel: "own" }],
		["detached own sound: no ⏭", { at: "hand", transport: false }, "skip", {}, null],
	]
	for (const [name, patch, verb, opts, want] of rows)
		assert.deepEqual(press_act(bed(patch), verb, opts), want, name)
})
