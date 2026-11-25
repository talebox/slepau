/**
 * **A sample belongs to a body** (`docs/vidni.md` §7.1) — the end-of-track jump,
 * as the room's own row sees it.
 *
 * A device's clock sample is `{position, duration, sampled_at}` and it **names no
 * body**. The row it lands on is the box's newest, so a sample taken of item 0
 * can be folded onto item 1 — a second, a length and an anchor that belong to a
 * body the screen has already left. Every reader of the bed's clock inherits the
 * lie; the sharpest one is the screen's own next start, which seeks its new body
 * to the row's second (`screen.js::start_bed_inner`).
 *
 * The cell below walks the one story a page can catch by itself: a track plays
 * out, the device advances to a **still** (a bed item the bed's element does not
 * hold), and the page's next sample — the one a tab coming back writes — is a
 * sample of the track. `echo()` may not state a clock for a body the element is
 * not holding: the row's own second stands until the element is on it.
 *
 * The arrival-order half of the same bug — a sample *composed* before a skip's
 * answer and delivered after it — is `./room_race.test.js`, and it cannot be
 * fixed here: a sample that names no body is the wire's own shape.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { SCREEN, room } from "./room.js"
import { sound } from "./sound.js"

const ITEMS = [
	{ id: "kama_tulip", title: "Kama", artist: "Ana", duration: 190 },
	{ id: "katu_rup", title: "Katu", artist: "Ana" },
	{ id: "sopa_lirun", title: "Sopa", artist: "Ana", duration: 120 },
]

const FACTS = {
	kama_tulip: { kind: "audio", name: "Kama" },
	katu_rup: { kind: "raster", name: "Katu" },
	sopa_lirun: { kind: "audio", name: "Sopa" },
}

/** The bed as the box holds it — the state every surface reads. */
const bed_of = (r) => r.box.row(SCREEN).bed

test("a sample of the body the screen left never lands on the row it moved to", async (t) => {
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

	// **the track plays out** and the device moves the bed on — to a still, so the
	// bed's element still holds the track it played (`@stores/sound` is one body:
	// a still goes to the presentation channel, `screen.js::bed_start`)
	el.end()
	await r.flush()
	assert.equal(bed_of(r).index, 1, "the screen advanced to the still")
	assert.equal(bed_of(r).position, 0, "and the still's own second is zero")
	assert.equal(get(sound).id, "kama_tulip", "the element was never on the still — a still has no body")
	assert.equal(get(r.screen.showing$).show.mode, "image", "the still is up on the presentation channel")

	// **the page comes back** (§6's refresh): the device says where the screen
	// really is — the element's own second, which belongs to the track. The hand is
	// on the screen first, so the bar it draws is the screen's row and not the
	// palm's own element (which still holds the track).
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	r.wake()
	await r.flush()

	// **the row's own second stands**: a sample of a body the row does not name is
	// not a clock for the item on it, and nothing may carry it across.
	assert.equal(bed_of(r).index, 1)
	assert.equal(bed_of(r).position, 0, "the still's row keeps the second it had")
	assert.ok(bed_of(r).sampled_at > 0, "and the screen still says it is up — a liveness word, not a clock")
	assert.ok(r.bar().position < 1, "the hand's bar reads the row, so it reads no clock the room does not have")

	// **and the room walks on**: the next item is a track, and it starts at its own
	// zero — the row the screen draws it from was never given the old one's second.
	await r.hand_press(() => r.hand.bar_skip())
	await r.flush()
	el.duration = 120
	el.fire("loadedmetadata")
	await r.flush()
	assert.equal(bed_of(r).index, 2)
	assert.equal(get(sound).id, "sopa_lirun")
	assert.equal(
		get(r.screen.showing$).show,
		null,
		"the still the bed itself drew left with the body it belonged to — a bed's drawing, never a cast",
	)
	assert.equal(el.currentTime, 0, "the new body starts at its beginning, not near the old one's end")
	assert.equal(get(sound).position, 0)
})
