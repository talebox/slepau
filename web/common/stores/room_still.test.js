/**
 * **A bed item that is not a sound** (`docs/vidni.md` §7.1, §7.3) — the two
 * halves of a `skip` that lands on a still, as the room's own row sees them.
 *
 * A still has no body on the bed's element. The track the row just left must not
 * be resumed under it (`screen.js::sync_element`: the element plays the row's
 * body, or nothing), the row holds nothing playing under the picture (the
 * drawing's own sample, which now speaks, says `playing: false`), and the new
 * item's row carries its own length rather than the one the `skip` did not name
 * (`cue.js::act_of`'s `duration: 0`).
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { SCREEN, room } from "./room.js"
import { sound } from "./sound.js"

const ITEMS = [
	{ id: "kama_tulip", title: "Kama", artist: "Ana", duration: 190 },
	{ id: "katu_rup", title: "Katu", artist: "Ana", duration: 45 },
]

const FACTS = {
	kama_tulip: { kind: "audio", name: "Kama" },
	katu_rup: { kind: "raster", name: "Katu" },
}

const bed_of = (r) => r.box.row(SCREEN).bed

test("a bed item that is not a sound is nobody's track, and is its own length", async (t) => {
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
	assert.equal(get(sound).playing, true, "the track is playing under the first item")
	assert.equal(bed_of(r).duration, 190, "and its length is the row's")

	// the next item is a picture: it has no body on the bed's element, so the
	// track the row just left is not resumed under it — and the row says so
	r.screen.skip()
	await r.flush()
	assert.equal(bed_of(r).index, 1)
	assert.equal(get(sound).id, "kama_tulip", "the element still holds the track it played")
	assert.equal(get(sound).playing, false, "and it was not resumed for a body the row does not name")
	assert.equal(bed_of(r).playing, false, "the row holds nothing playing under the picture")
	assert.equal(bed_of(r).position, 0, "the item's own second")
	assert.equal(bed_of(r).duration, 0, "and the item's own length, not the one the skip left")
	assert.ok(bed_of(r).sampled_at > 0, "the drawing's own sample anchors the row")
})
