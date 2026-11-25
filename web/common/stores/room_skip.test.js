/**
 * **A list is not a ring** (`docs/vidni.md` §7.9) — the last item's `skip`, as the
 * room's own row sees it.
 *
 * `skip` is translated to the next index, and at the end there is no next item:
 * the old act named one, the device drew `unknown` (*"nothing plays: unknown"*)
 * and the room went blank where a track was playing. The truth is the list, so
 * the press that knows its length does not make it (`hand.js::bar_skip`, with the
 * `of` the bar draws as *2 of 9*) and the act refuses a step past the end whoever
 * asks (`cue.js::act_of`).
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { SCREEN, room } from "./room.js"
import { sound } from "./sound.js"

const ITEMS = [
	{ id: "kama_tulip", title: "Kama", artist: "Ana", duration: 190 },
	{ id: "sopa_lirun", title: "Sopa", artist: "Ana", duration: 120 },
]

const FACTS = {
	kama_tulip: { kind: "audio", name: "Kama" },
	sopa_lirun: { kind: "audio", name: "Sopa" },
}

const bed_of = (r) => r.box.row(SCREEN).bed

test("the last item's skip asks for nothing and the room keeps playing it", async (t) => {
	const r = room({
		facts: FACTS,
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }],
	})
	t.after(() => r.close())
	const el = r.element()
	await r.flush()
	r.play_list({ kind: "playlist", key: "playlist:ruben/p1", title: "Kitchen list", items: ITEMS, index: 0 })
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 30
	el.fire("timeupdate")
	await r.flush()

	// a hand steps to the last item — a press that has somewhere to go
	await r.hand_press(() => r.hand.bar_skip())
	await r.flush()
	assert.equal(bed_of(r).index, 1, "the last item is up")
	assert.equal(get(sound).id, "sopa_lirun")
	assert.equal(r.bar().index, 1)
	assert.equal(r.bar().of, 2, "the bar knows the list's length — it draws `2 of 2`")

	// **the last item's next**: the press is not made at all, and the room does
	// not blank — the track keeps playing on its own row
	const wrote = r.box.accepted.length
	await r.hand_press(() => r.hand.bar_skip())
	await r.flush()
	assert.equal(r.box.accepted.length, wrote, "no act was written for a step off the end")
	assert.equal(bed_of(r).index, 1, "the row still names the item that is up")
	assert.equal(bed_of(r).playing, true, "and it is still playing")
	assert.equal(bed_of(r).source, "playlist:ruben/p1")
	assert.equal(get(sound).id, "sopa_lirun")
	assert.equal(get(sound).playing, true)
	assert.equal(r.box.row(SCREEN).error, undefined, "nothing was refused: no item was ever named")
})

test("the screen's own ⏭ at the last item asks for nothing too", async (t) => {
	// **the other road of the same press** (`docs/vidni.md` §7.9): the bar's ⏭ is
	// `hand.js::bar_act`, the room's own arrow is `screen.js::screen_press`, and
	// both are `press.js::press_act` over the same state — so the room refuses the
	// step past the end exactly where the hand's bar does, and names no index no
	// item holds
	const r = room({
		facts: FACTS,
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }],
	})
	t.after(() => r.close())
	const el = r.element()
	await r.flush()
	r.play_list({ kind: "playlist", key: "playlist:ruben/p1", title: "Kitchen list", items: ITEMS, index: 0 })
	await r.flush()
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 30
	el.fire("timeupdate")
	await r.flush()

	await r.as_screen(() => r.screen.skip())
	await r.flush()
	assert.equal(bed_of(r).index, 1, "the room's own ⏭ walks the list")
	// …and at the last item it is not a press at all: no act, and the room does
	// not blank on an index no item holds
	const wrote = r.box.accepted.length
	assert.equal(r.screen.skip(), null, "the last item's ⏭ asks for nothing")
	await r.flush()
	assert.equal(r.box.accepted.length, wrote, "no act was written")
	assert.equal(bed_of(r).index, 1, "the row still names the item that is up")
	assert.equal(bed_of(r).playing, true, "and it is still playing")
	assert.equal(r.box.row(SCREEN).error, undefined, "nothing was refused: no item was ever named")
})
