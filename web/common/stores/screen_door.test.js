/**
 * **The corner's list, before the hand knows its own name** (`docs/vidni.md`
 * §7.1) — the owner: *"look at how buggy the taps here feel"*, and the first
 * finding under it: the corner could offer the device this page *is*.
 *
 * `marks_of` filters the picker's rows by `me()` (`@stores/pose::device$`), and
 * the device name is filled **asynchronously at boot** (`pose.js::boot`, the
 * shell's `shell_state` answer). While it is `""` the filter compares every row
 * against `""`, drops nothing, and the page's own row — the palm's own sound —
 * stands as a pill. A press at it claims itself, attaches, and `attach()`
 * pauses the page's own element: the exact self-attach §7.1 forbids.
 *
 * So the guard is not in the filter's comparison but *before* it: an empty
 * `who` is "no list yet". A corner has nothing safe to offer until it knows
 * which row is its own.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { device$ } from "./pose.js"
import { marks_of } from "./screen_door.js"
import { readFileSync } from "node:fs"

/** **The door and its handover**, as one text: `take` is what every door presses
 *  (`Screens.svelte`, `ScreensPanel`, the corner, rilti's bar), and the rule it
 *  runs beside `attach` lives in `hand.js` — a rule about a body playing, which
 *  no pure cell can hold. */
const DOOR = readFileSync(new URL("./screen_door.js", import.meta.url), "utf8")
const HAND = readFileSync(new URL("./hand.js", import.meta.url), "utf8")

/** The picker's rows: this page's own device, and two others. */
const ROWS = [
	{ device: "kitchen", name: "Kitchen" },
	{ device: "hall", name: "Hall" },
	{ device: "porch", name: "Porch" },
]

const devices = (rows) => rows.map((row) => row.device)

test("a corner with no name offers nothing, and a known one never itself", () => {
	const was = get(device$)
	try {
		// **before the boot settles** (`device$` is `""`): a filter against
		// nothing drops nothing — the old list was all three rows, this page's own
		// included. The door waits instead of offering the self-press.
		device$.set("")
		assert.deepEqual(marks_of(ROWS), [], "an unknown who is no list, not every row")

		// **once the name is known**: this page's row is dropped, the others stand
		device$.set("kitchen")
		assert.deepEqual(devices(marks_of(ROWS)), ["hall", "porch"], "the palm is not a screen to itself")

		// …and the screen this hand is on is kept even after its row leaves the
		// picker (`marks_of`'s own addition) — but only once the name is known
		assert.deepEqual(devices(marks_of([], "kitchen")), ["kitchen"])
		assert.deepEqual(marks_of([], "kitchen"), [{ device: "kitchen", name: "" }])
		device$.set("")
		assert.deepEqual(marks_of([], "kitchen"), [], "not even the attached row before the name")
	} finally {
		device$.set(was)
	}
})

test("a press that arrives with a body playing hands it over, and never steals a screen", () => {
	// **one seam, every door**: `take` is claim, then the handover, then attach —
	// and the handover comes before `attach`'s pause, because a pause is a store
	// write and the reading is the state the press was made in. **`carry: false`**
	// is a press that brings its own body: the record it is about to send is the
	// one the screen gets, so the palm's must not be handed over first.
	assert.match(
		DOOR,
		/release = claim\(device\);\s*\n\s*if \(carry\) hand_over\(device\);\s*\n\s*attach\(device\);/, ","
	)
	// **a second take of the screen this hand is already on is not a press**: a
	// surface that mounts with an attachment standing asks again, and the press
	// would pause a palm that never left — or move a body nobody meant to move
	assert.ok(
		DOOR.includes('if (String(get(attached$) ?? "") === String(device)) return;'),
		"a re-take of the screen this hand is on is not a press",
	)
	// **the rule** (`docs/vidni.md` §7.2's act table): nothing playing or nothing
	// nameable moves nothing; a screen already active is never stolen from
	assert.match(HAND, /if \(!held\.playing \|\| !held\.id\) return Promise\.resolve\(\)/)
	assert.match(HAND, /if \(active_of\(row\)\) return Promise\.resolve\(\)/, "a move is not a takeover")
	// **one act, and it carries the second** (`cue_acts.js`'s `play`): a following
	// `seek` lost it — a screen seeks only when a *patch* names a second
	// (`screen.js:801`, `:885`), and the seek landed while the element was loading,
	// so the song started at 0 (the owner, 2026-12-03). **The second is the
	// hand's own rule and it lives in `cast`** (`held_second`): a press that brings
	// its own body (`carry: false`) named none and started the item at `0:00` (the
	// owner, after the #322 handover), so this seam no longer spells it a second
	// time — one rule, one place.
	assert.match(HAND, /const position = opts\.position \?\? held_second\(verb, opts, held\)/)
	assert.match(HAND, /return names && names === id \? held\.position : null/)
	assert.doesNotMatch(HAND, /position: held\.position/, "one rule, not two spellings")
	assert.doesNotMatch(HAND, /cast\(key, "seek"/, "one act, not two")
	// **and the palm is empty, not paused** (`sound.js::stop`): a refused write
	// rejects, so a move that did not happen leaves the body playing here
	assert.match(HAND, /\.then\(\(\) => sound_stop\(\)\)\s*\n\s*\/\/ .*\n\s*\.catch\(\(\) => \{\}\)/)
})
