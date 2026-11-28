/**
 * **Attaching, and letting go** (`docs/vidni.md` §7.1, §7.2, §7.4) — the hand's
 * half over a box it reads one screen from, and the two states a bar must not
 * confuse: *waiting for the screen…* (a claim whose read has not been answered
 * yet) and the bar itself (the row the box holds, with no press in between).
 *
 * The bug this pins: a claim drew `landing` for a screen it was attached to and
 * reading fine, because the one row its reading exists for was folded away as
 * "not a screen" (`cue.js::drawn_rows` is a *roster* fold, and a `stage/{device}`
 * answer names no device of its own). It was invisible in the common flow — a
 * hand usually presses something right after attaching, and a press's answer is
 * spliced with its device — so only the attach-then-read path showed it.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { SCREEN, room } from "./room.js"
import * as hand from "./hand.js"
import { pause as sound_pause, play as sound_play, sound } from "./sound.js"


const ITEM = { id: "kama_tulip", title: "Kama", artist: "Ana", duration: 190 }

test("a claim reads the screen it is on, and a quiet screen is not a screen a hand is on", async (t) => {
	const r = room({
		facts: { kama_tulip: { kind: "audio", name: "Kama" } },
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: [ITEM.id] }],
	})
	t.after(() => r.close())
	const el = r.element()
	await r.flush()
	r.play_list({ kind: "playlist", key: "playlist:ruben/p1", title: "Kitchen list", items: [ITEM], index: 0 })
	await r.flush()
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 187
	el.fire("timeupdate")
	await r.flush()

	// **a detached hand reads its own palm** (§7.1): nothing of the screen's
	const before = r.box.accepted.length
	assert.equal(r.bar().pose, "own")
	assert.equal(get(r.hand.remote$), null)

	await r.as_hand(() => r.hand.attach(SCREEN))
	assert.equal(r.attached(), SCREEN, "the hand is on the screen at once")
	assert.equal(r.bar().pose, "landing", "and has nothing to draw a bar from yet")
	assert.equal(get(r.hand.remote$), null)

	// **the box answers the claim's read** — and that is the whole of it: no
	// press, no act, nothing spliced in by a write.
	await r.flush()
	assert.equal(r.bar().pose, "bar", "the reading landed, so the bar is the screen's")
	assert.equal(get(r.hand.remote$).device, SCREEN)
	assert.equal(get(r.hand.remote$).id, "kama_tulip")
	assert.ok(get(r.hand.remote$).position >= 187, "the row's own second, extrapolated on this page")
	assert.equal(r.claimed().quiet, false)
	assert.equal(r.claimed().stage.bed.playing, true)
	assert.equal(
		r.box.accepted.length,
		before,
		"the row the claim drew is the one it read — nothing was written to make it legible",
	)

	// **a screen that goes quiet is not a screen a hand is on** (§7.1, §7.4): the
	// box drops the row (a device that stopped beating, a pruned row), and the
	// claim fails rather than counting up a television that is off.
	r.box.remove(SCREEN)
	await r.flush()
	assert.equal(r.claimed().quiet, true)
	assert.equal(r.bar().pose, "quiet", "attached and quiet is its own state, not a landing")
	assert.equal(get(r.hand.remote$), null, "a quiet screen lends no bar")
	assert.equal(r.attached(), SCREEN, "the attachment is the hand's until it lets go")
})

/**
 * **A hand that arrives with a body playing brings it along** (`docs/vidni.md`
 * §7.2, §7.5) — `hand.js::hand_over`, the seam every door runs beside `attach`.
 *
 * The bug this pins: pressing a screen while the palm was playing paused the
 * palm and left the screen as it was, so the song a person pressed to move
 * stopped at both ends. The handover is two acts at that device (`play` and then
 * `seek` — `cue_acts.js:193-205` hardcodes a named record's first second) and
 * an **empty** palm after them (`stop`, not `pause`: the body moved).
 */
test("the palm's body moves to the screen it is carried to, and the palm is left empty", async (t) => {
	const r = room({ facts: { kama_tulip: { kind: "audio", name: "Kama" } } })
	t.after(() => r.close())
	const el = r.element()
	await r.flush()

	// a body of the hand's own, playing here (a one-off sound, not a queue)
	await r.as_hand(() => sound_play({ id: "kama_tulip", src: "/kurji/kurji/kama_tulip", kind: "audio", title: "Kama" }))
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 42
	el.fire("timeupdate")
	await r.settle()
	assert.equal(get(sound).playing, true, "the palm is playing")
	const before = r.box.accepted.length

	// a door's press at a screen holding nothing: the move — written inside the
	// hand's turn and read after the flush (a press's promise *is* the box's reply)
	r.hand_press(() => hand.hand_over(SCREEN))
	await r.flush()
	// the handover is a press's own promise (`take` does not await it), so the palm is
	// emptied a turn after the box's answer — one more flush is what a browser's own
	// task boundary would give it
	await r.flush()
	// **the hand's own act**, and it carries the second — the device's beat beside it
	// is the room's one element noticing the pause, not the handover
	const acts = r.box.accepted
		.slice(before)
		.map((one) => one.act)
		.filter((act) => act.by === r.phone)
	// **one act, not two** (`cue_acts.js`'s `play`): a `play` and then a `seek` lost
	// the second — a screen only seeks when a *patch* names one (`screen.js:801`,
	// `:885`), and the seek landed while the element was still loading, so the song
	// started at 0 (the owner, 2026-12-03)
	assert.equal(acts.length, 1, "one act, not two")
	assert.equal(acts[0].bed.record, "kama_tulip", "the body, as the screen's bed")
	assert.equal(acts[0].bed.playing, true)
	assert.equal(acts[0].bed.position, 42, "the palm's own second rides the play")
	// **and the palm is empty, not paused** — `stop` is `EMPTY` (`sound.js:115`), and
	// that call is pinned in `screen_door.test.js`. This harness cannot witness it:
	// `room()` mounts both devices in one document, so the screen half applies the
	// same bed to the *same* element a flush after the handover stops it, and the
	// palm reads loaded again. A browser has two elements.
})
