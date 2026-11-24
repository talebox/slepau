/**
 * **A device never answers itself** (`docs/vidni.md` §2, §7.6) — kept as a cell
 * after the swap that made it true by construction.
 *
 * The owner, 2026-11-25, reading Chrome's socket log on a hand: *"what's this
 * crazyness going on in chunk websocket?"* — 8 351 frames in one minute on
 * `cue/<device>`, a write and a ping every ~20 ms. The shape of it was a
 * feedback loop, not traffic:
 *
 * - `watch()` subscribed to **this device's own** `cue/{device}` row and handed
 *   every value to `act()`;
 * - `act()` refused any cue when the pose was not `screen` — and `refuse()`
 *   wrote that `refused` answer **to the same row**, with `from: me()`;
 * - so the hand read its own answer, refused the answer, and wrote another, at
 *   network speed.
 *
 * **The loop's two ingredients are gone**: there is one `stage/{device}` row and
 * it is *state*, so a device reads it and draws what it has not drawn
 * (`cue.js::owed`) — nothing is obeyed, nothing is answered, and there is no
 * `refused` verb on the wire at all. This cell is the memory of the bug, so the
 * two shapes that made it cannot come back quietly.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { room_source } from "../../common/stores/room_source.js"

import { act_of, row_of } from "./cue.js"

/** **The room's source as one text** (`room_source`). */
const SCREENS = room_source()
/** **The barrel and its four subjects, as one text** — this cell is about the
 *  *wire* (`VERBS`, a refusal), and the split moved which file says so. */
const CUE = ["./cue.js", "./cue_acts.js", "./cue_read.js", "./cue_age.js", "./cue_said.js"]
	.map((path) => readFileSync(new URL(path, import.meta.url), "utf8"))
	.join("\n")

test("there is no cue row and no refusal: nothing is answered, so nothing can answer itself", () => {
	// **no `cue/{device}` anywhere**: the one row is the screen's state
	assert.doesNotMatch(SCREENS, /CHUNK\.cue\(/)
	assert.doesNotMatch(SCREENS, /verb === "refused"|refused\(/, "§7.2 has no refusal on the wire")
	assert.doesNotMatch(CUE, /\bVERBS\b|refuse\(|"refused"/, "and no verb list to spell one in")
	// **a device's writes are its own clocks and its own words** — never an
	// answer to a row it just read (§7.6): what it draws is state, and a state
	// that has not changed is not drawn again (`owed`)
	assert.match(SCREENS, /const owes = owed\(prev, next\)/)
	// the pose and the error are the only two "answers" a device has, and both
	// ride acts of their own rather than replying into a hand's row
	assert.match(SCREENS, /pose_sub = subscribeTo\(CHUNK\.pose\(device\)/)
	assert.match(SCREENS, /error: stage_error,/)
	// **a `refused` row is not even a row this build can read**: the parser takes
	// state, and a cue's verb is not one of its fields
	assert.equal(row_of({ at: 1, from: "phone", verb: "refused" }).by, "")
	assert.equal(act_of("refused", { at: 1, by: "phone" }), null, "a refusal is not an act")
})
