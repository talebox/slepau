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

// ── one clock per burst (`time_marks`) ─────────────────────────────────

/** A person's message at `at`, by the same author unless told otherwise. */
const line = (at, author = "alice") => msg("user", { at, author })

const marked = (list, now) => time_marks(list, now).map((m) => m.i)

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

test("the words a burst states are `time_of`'s own, and an empty log states nothing", () => {
	const at = 1_800_000_000
	const [mark] = time_marks([line(at)])
	assert.equal(mark.i, 0)
	assert.equal(mark.secs, at)
	assert.equal(mark.text, time_of(at), "the clock reading, never a relative phrase")
	assert.deepEqual(time_marks([]), [])
	assert.deepEqual(time_marks(undefined), [], "and no crash when the log has not arrived")
})
