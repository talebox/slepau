/**
 * **A device never answers itself** (`docs/vidni.md` §2, §7.6).
 *
 * The owner, 2026-11-25, reading Chrome's socket log on a hand: *"what's this
 * crazyness going on in chunk websocket?"* — 8 351 frames in one minute on
 * `cue/<device>`, a write and a ping every ~20 ms. The shape of it is in
 * `@stores/screens` and it is a feedback loop, not traffic:
 *
 * - `watch()` subscribes to **this device's own** `cue/{device}` row and hands
 *   every value to `act()`;
 * - `act()` refuses any cue when the pose is not `screen` — and `refuse()`
 *   writes that `refused` answer **to the same row**, with `from: me()`;
 * - so the hand read its own answer, refused the answer, and wrote another,
 *   at network speed. `refused_at` could not stop it: every row it wrote was
 *   newer than the last.
 *
 * Two facts close it, and both are one line in `act()`: a row this device wrote
 * is its own act rather than a cue addressed to it, and a `refused` row is an
 * **answer** wherever it comes from — refusing an answer is how the loop began.
 *
 * A store wired to a socket is proved on the lane, not here; what a cell can
 * hold is that the two guards stand in the one function that can obey a row,
 * and that they stand **before** anything is written.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const SCREENS = readFileSync(new URL("../../common/stores/screens.js", import.meta.url), "utf8")

/** The body of `async function act(raw)`, which is where a row is judged. */
function act_body() {
	const start = SCREENS.indexOf("async function act(raw)")
	assert.ok(start > 0, "screens.js still spells one `act(raw)`")
	const end = SCREENS.indexOf("\n}\n", start)
	assert.ok(end > start, "and it still has an end")
	return SCREENS.slice(start, end)
}

test("a device never answers itself, and never refuses a refusal", () => {
	const body = act_body()
	// the row this device wrote is its own act, not a cue addressed to it
	assert.match(
		body,
		/if \(row\.from && row\.from === me\(\)\) return/,
		"a row from this device is not a cue to obey",
	)
	// …and an answer is never answered
	assert.match(
		body,
		/if \(row\.verb === "refused"\) return/,
		"a `refused` row is an answer, never a cue",
	)
	// both guards sit before the two things that can write: `refuse` and the
	// act itself. A guard after either of them would still let the loop run.
	const guard = body.indexOf("row.from === me()")
	const refusal = body.indexOf("row.verb === \"refused\"")
	const writes = body.indexOf("request.action")
	assert.ok(guard > 0 && refusal > guard, "the two guards, in that order")
	assert.ok(writes > refusal, "and both before the act's own branches")
})

test("the refusal still lands on the device's own row, which is why it echoes", () => {
	// the loop's other half: `refuse` writes to `me()`. If this ever moved to the
	// *sender's* row the guard above would be unnecessary — and that is a design
	// change, not a refactor, so the cell says which it is.
	const start = SCREENS.indexOf("function refuse(row, hand = false)")
	const body = SCREENS.slice(start, SCREENS.indexOf("\n}\n", start))
	assert.match(body, /const device = me\(\)/, "the answering device is this one")
	assert.match(body, /put\(\s*\n?\s*device/, "and the answer is written to its own cue row")
})
