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
