/**
 * Runs of one voice (`lib/runs.js`): where the log owes a name, and which
 * message states a time.
 *
 * **One name per run** (`docs/tavla.md` §0): a room's name belongs to what a
 * person said, and the head of a speaker's run is where it is drawn. Two
 * things this file exists to keep apart: a run of the *same* person continues
 * (no name on the second bubble), and **a box called anna is not anna** — the
 * role stays in the key, so the two voices never fold into one run.
 *
 * **One clock per burst** (the owner's ruling, 2026-09-28): a message's time is
 * worth saying once, so a voice's stretch of messages **under a minute apart**
 * states it at its first message and nowhere else (`time_marks`). Nine clocks
 * for one quick back-and-forth were a jumble; a new voice, a real pause, the
 * next day, and a message the device still owes each open a burst of their own.
 * A drawn list is a **window** whose top is cut mid-history, so its first row
 * states a clock only where the message standing over it (`above`, the box's
 * own predecessor) says the burst really opens there — that predecessor is
 * handed in too, so the boundary is held without a browser as well.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { is_run_head, speaker_of, time_marks } from "./lib/runs.js"
import { time_of } from "./lib/time.js"

const msg = (role, fields = {}) => ({ role, ...fields })

test("a speaker's run opens once, and continues while it is the same voice", () => {
	const log = [
		msg("user", { author: "alice" }),
		msg("user", { author: "alice" }),
		msg("user", { author: "bob" }),
		msg("assistant", { name: "Lyra" }),
		msg("assistant", { name: "Lyra" }),
		msg("user", { author: "bob" }),
	]
	assert.deepEqual(
		log.map((_, i) => is_run_head(log, i)),
		[true, false, true, true, false, true],
		"a head opens a run; the same voice after it does not"
	)
})

test("a box called anna does not fold into anna's run", () => {
	const anna = msg("user", { author: "anna" })
	const box = msg("assistant", { name: "anna" })
	assert.notEqual(speaker_of(anna), speaker_of(box), "the role is part of the voice")
	assert.ok(is_run_head([anna, box], 1), "so the box's first word opens its own run")
	assert.ok(is_run_head([box, anna], 1), "…and anna's answer to it opens hers")
	assert.equal(speaker_of(msg("user", { name: "anna" })), "user:anna", "a person's word is the author")
	assert.equal(speaker_of(msg("assistant", { name: "anna" })), "assistant:anna")
})

test("a missing name is one voice, not a new run", () => {
	// The box's name and an unnamed author both read as the empty string, so a
	// run of them still continues — the log would otherwise open a run per line.
	assert.equal(speaker_of(msg("assistant")), speaker_of(msg("assistant", { name: "" })))
	const log = [msg("user", {}), msg("user", { author: "" }), msg("user", { author: "bob" })]
	assert.deepEqual(log.map((_, i) => is_run_head(log, i)), [true, false, true])
})

test("a window's first row reads the message above it", () => {
	// The list handed in is a *window* (`docs/tavla.md` §3): its first row is a
	// head only when the box's own predecessor (`before`) is another voice — the
	// neighbour a slice would otherwise lose.
	const alice = msg("user", { author: "alice" })
	const alice2 = msg("user", { author: "alice" })
	assert.equal(is_run_head([alice2], 0, alice), false, "the run continues into the window")
	assert.equal(is_run_head([alice2], 0, msg("user", { author: "bob" })), true, "another voice opens it")
	assert.equal(is_run_head([alice2], 0, msg("assistant", { name: "alice" })), true, "the role is part of the voice here too")
	// Nothing known above — the log's first message, or a window whose
	// predecessor this device does not hold — states the name: a redundant name
	// is not the same fault as a run with none at all.
	assert.equal(is_run_head([alice2], 0), true)
	assert.equal(is_run_head([alice2], 0, null), true)
	// Inside the window the rule is unchanged: the neighbour drawn above.
	const win = [alice, alice2, msg("user", { author: "bob" })]
	assert.deepEqual(win.map((_, i) => is_run_head(win, i, msg("user", { author: "bob" }))), [
		true,
		false,
		true,
	])
})

// ── one clock per burst (`time_marks`) ─────────────────────────────────

/** A person's message at `at`, by the same author unless told otherwise. */
const line = (at, author = "alice") => msg("user", { at, author })

const marked = (list, now) => time_marks(list, now).map((m) => m.i)

/** The same, for a **window**: `above` is the message standing over the list
 *  (`lib/messages.js::predecessor`), handed in for the first row's sake. */
const windowed = (list, above) => time_marks(list, undefined, above).map((m) => m.i)

test("one clock describes a burst: one voice, under a minute apart", () => {
	assert.deepEqual(
		marked([line(1000), line(1030), line(1059), line(1080)]),
		[0],
		"a quick back-and-forth of one voice states its time once, at its head"
	)
	assert.deepEqual(marked([line(1000), line(1060)]), [0, 1], "a minute between them opens a burst")
	assert.deepEqual(marked([line(1000), line(1030), line(2000)]), [0, 2], "…and so does a real pause")
	assert.deepEqual(
		marked([line(1000, "alice"), line(1030, "alice"), line(1040, "bob"), line(1050, "bob")]),
		[0, 2],
		"another voice opens its own burst — the clock never crosses a speaker"
	)
	assert.deepEqual(
		marked([line(1000, "alice"), line(1030, "bob"), line(1040, "alice")]),
		[0, 1, 2],
		"two people trading lines state each of their own"
	)
})

test("a day turns, and a message still owed, each open a burst", () => {
	// A clock never describes two days (`lib/time.js::day_of` — the day labels'
	// own cut): half a minute across midnight is still a new burst.
	const midnight = Math.floor(new Date(2026, 8, 28, 23, 59, 30).getTime() / 1000)
	assert.deepEqual(marked([line(midnight), line(midnight + 30)]), [0, 1])
	// A message the device still owes reads as *now* — the way `day_labels`
	// reads it — so a ghost said this minute joins the burst that is open.
	const now = new Date(2026, 8, 28, 12, 0, 0)
	const secs = Math.floor(now.getTime() / 1000)
	assert.deepEqual(marked([line(secs - 20), msg("user", { author: "alice" })], now), [0])
	assert.deepEqual(marked([line(secs - 600), msg("user", { author: "alice" })], now), [0, 1])
})

test("a window's first row states a clock only where its burst really opens", () => {
	// A window's top is cut mid-history (`docs/tavla.md` §3): the row standing
	// over it is handed in as `above` (`lib/messages.js::predecessor`), and the
	// first row states its clock only where the burst opens there by the rule's
	// own test — another voice, a minute or more since the predecessor, or the
	// day turned. A clock over a burst that began off-page is the claim this
	// stops; the name such a row wears is `is_run_head`'s separate ruling.
	const alice = { key: "k1", message: line(1000) }
	assert.deepEqual(windowed([line(1030)], alice), [], "same voice, under a minute: the burst continues")
	assert.deepEqual(windowed([line(1060)], alice), [0], "a minute since the row above opens one")
	assert.deepEqual(windowed([line(1000, "bob")], alice), [0], "another voice opens its own")
	// Half a minute across midnight is still a new burst (`lib/time.js::day_of`).
	const late = Math.floor(new Date(2026, 8, 28, 23, 59, 30).getTime() / 1000)
	assert.deepEqual(windowed([line(late + 30)], { key: "k2", message: line(late) }), [0], "the day turning opens one")
	// Something stands above that nobody can read — a key this device does not
	// hold, or a message with no `at`: no clock is claimed for a boundary nobody
	// can see. The rows after it are read against the window's own neighbour, so
	// their bursts open as usual.
	assert.deepEqual(windowed([line(1030)], { key: "z", message: null }), [], "an unread row above states nothing")
	assert.deepEqual(
		windowed([line(1030)], { key: "z", message: msg("user", { author: "alice" }) }),
		[],
		"…and neither does one whose `at` this device does not hold",
	)
	assert.deepEqual(windowed([line(1030), line(1200)], { key: "z", message: null }), [1])
	// Nothing above is the whole log, and today's reading exactly.
	assert.deepEqual(windowed([line(1000), line(1030)], null), marked([line(1000), line(1030)]))
})

test("the words a burst states are `time_of`'s own, and an empty log states nothing", () => {
	const at = 1_800_000_000
	const [mark] = time_marks([line(at)])
	assert.equal(mark.i, 0)
	assert.equal(mark.secs, at)
	assert.equal(mark.text, time_of(at), "the clock reading, never a relative phrase")
	assert.deepEqual(time_marks([]), [])
	assert.deepEqual(time_marks(undefined), [], "and no crash when the log has not arrived")
})
