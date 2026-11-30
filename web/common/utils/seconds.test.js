/**
 * **One formatter, five surfaces, one cell per shape.** The tree used to spell
 * "seconds in words" in five places (`@utils/media`'s player clock,
 * `@utils/utils`'s label, kurji's card, rilti's shelf, tavla's turn) and a
 * sixth in the librarian's row; they disagreed under a minute, and the `0 min`
 * bug was fixed in one copy only (rilti's shelf, audit row 10). `seconds.js` is
 * the one body now, with the shapes as parameters — so this file asks every
 * shape the same five instants: sub-minute, exactly a minute, an hour, a day,
 * and zero. The shapes are allowed to differ; the *fixes* are not.
 */
import test from "node:test"
import assert from "node:assert/strict"

import {
	SECONDS,
	ago,
	duration_pretty,
	duration_word,
	played_pretty,
	second_to_pretty,
	seconds_said,
	spent_text,
	time_readout,
	time_said,
} from "./seconds.js"

/** The five instants every shape is asked: 29 s, 1 min, 1 h, 1 day, none. */
const CELLS = [29, 60, 3600, 86400, 0]

test("the five instants, in every shape's own words", () => {
	const rows = {
		// a player's m:ss — rounding is the standalone length's rule
		"clock (round)": CELLS.map((s) => duration_pretty(s)),
		// a player's m:ss — flooring is the played second's rule
		"clock (floor)": CELLS.map((s) => played_pretty(s)),
		// an ingest estimate / a turn: one or two units, no padding
		"words (floor, least m)": CELLS.map((s) => duration_word(s)),
		"words (round, least s)": CELLS.map((s) => spent_text(s)),
		// a shelf: minutes, never seconds
		"minutes": CELLS.map((s) => time_said(s)),
		// a label beside a named quantity: the largest single unit, spaced
		"units": CELLS.map((s) => second_to_pretty(s)),
		// a row's relative reading: the only shape whose zero is a word
		"ago": CELLS.map((s) => ago(s)),
	}
	assert.deepEqual(rows, {
		"clock (round)": ["0:29", "1:00", "1:00:00", "24:00:00", undefined],
		"clock (floor)": ["0:29", "1:00", "1:00:00", "24:00:00", undefined],
		"words (floor, least m)": ["29s", "1m", "1h", "24h", "0s"],
		"words (round, least s)": ["29s", "1m", "1h", "24h", ""],
		minutes: ["<1 min", "1 min", "1 h 00", "24 h 00", ""],
		units: ["29 s", "1 m", "1 h", "1 d", undefined],
		ago: ["just now", "1 minute ago", "1 hour ago", "1 day ago", "just now"],
	})
})

test("the differences that are real stay parameters", () => {
	// **Rounding**: a length nobody stands beside is a measurement (`…:00` at
	// 59.9 s), while a played second is one that has passed (`0:59`).
	assert.equal(duration_pretty(59.9), "1:00")
	assert.equal(played_pretty(59.9), "0:59")
	// **Rounding, words**: an estimate must not promise a minute it has not
	// reached; a turn that took 59.9 s took a minute.
	assert.equal(duration_word(59.9), "59s")
	assert.equal(spent_text(59.9), "1m")
	// **`least`**: an estimate drops the seconds once a minute is said, a turn
	// keeps them.
	assert.equal(duration_word(90), "1m")
	assert.equal(spent_text(90), "1m 30s")
	assert.equal(duration_word(3660), "1h 1m")
	assert.equal(spent_text(3660), "1h 1m")
	// **a played second is never a broken face**: a length under the first
	// second, or a number nobody can read, is no clock at all.
	assert.equal(played_pretty(0.4), undefined)
	assert.equal(duration_pretty(0.4), "0:00")
	assert.equal(played_pretty(Infinity), undefined)
	assert.equal(played_pretty("nope"), undefined)
	// **the label keeps its own grammar**: a space, a negative span, and a
	// fractional year (the M/Y under-ten rule the house already had).
	assert.equal(second_to_pretty(-30), "-30 s")
	assert.equal(second_to_pretty(0), undefined)
	assert.equal(second_to_pretty(3 * SECONDS.Y), "3.0 Y")
	assert.equal(second_to_pretty(3600, 1), "1.0 h")
	// **`<1 min` is the shelf's sub-minute word**, never `0 min` (audit row 10)
	assert.equal(time_said(29), "<1 min")
	assert.equal(time_said(0), "")
	// **the player's pair floors together** (`time_readout`), and a length
	// nobody knows yet is the head alone.
	assert.equal(time_readout(7.9, 44.9), "0:07 / 0:44")
	assert.equal(time_readout(7, undefined), "0:07")
	// **every shape answers the same five cells through one body** — the shape
	// argument is the only switch, and an unknown one is the words default.
	assert.equal(seconds_said(90, "words", { least: "s" }), "1m 30s")
	assert.equal(seconds_said(90, "words", { least: "m" }), "1m")
})
