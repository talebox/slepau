/**
 * Runs of one voice (`lib/runs.js`): where the log owes a name.
 *
 * **One name per run** (`docs/tavla.md` §0): a room's name belongs to what a
 * person said, and the head of a speaker's run is where it is drawn. Two
 * things this file exists to keep apart: a run of the *same* person continues
 * (no name on the second bubble), and **a box called anna is not anna** — the
 * role stays in the key, so the two voices never fold into one run.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { is_run_head, speaker_of } from "./lib/runs.js"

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
