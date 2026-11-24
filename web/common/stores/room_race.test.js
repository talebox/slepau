/**
 * **A sample that names no body** (`docs/vidni.md` §7.1) — the arrival-order half
 * of the end-of-track jump, kept as a cell so the follow-up has somewhere to land.
 *
 * A device's sample is `{position, duration, sampled_at}`; the **body** it was
 * read off is not on the wire. So a sample composed while the row still named
 * item 0, and delivered after the box folded a hand's `skip` in, is folded onto
 * item 1: the row says the new body is at the old body's second, and the screen's
 * own start then seeks the new track there (`screen.js::start_bed_inner`) — the
 * track begins just before its end and the list runs away.
 *
 * **This cannot be fixed on the client.** At the moment `echo()` composes the
 * sample the element really is on the body the row names — the row has not moved
 * yet — so no client-side rule can know it is about to be obsolete. What is
 * missing is the one word the wire does not carry: which record the sample was
 * read from (a `bed.body` beside `position`/`sampled_at`, refused by the box when
 * it is not the row's body). `echo()` is held to that rule already
 * (`./room_tail.test.js`); this cell is the other half, and it is skipped until
 * the shape exists rather than inventing one here.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { SCREEN, room } from "./room.js"
import { sound } from "./sound.js"

const ITEMS = [
	{ id: "kama_tulip", title: "Kama", artist: "Ana", duration: 190 },
	{ id: "sopa_lirun", title: "Sopa", artist: "Ana", duration: 200 },
]

const FACTS = {
	kama_tulip: { kind: "audio", name: "Kama" },
	sopa_lirun: { kind: "audio", name: "Sopa" },
}

const bed_of = (r) => r.box.row(SCREEN).bed

test(
	"a sample composed before a skip's answer stands aside when it lands",
	{
		skip: "needs the wire to carry the body a sample was read from (`bed.body`, refused by the box when it is not the row's): the sample is composed while the row still names item 0, so no client-side rule can know it will land on item 1",
	},
	async (t) => {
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
		el.currentTime = 185
		el.fire("timeupdate")
		await r.flush()
		await r.as_hand(() => r.hand.attach(SCREEN))
		await r.flush()

		// **the hand's skip goes first, and the device's own beat is composed behind
		// it**: the device has not heard the skip yet, so its element really is on
		// item 0 and its sample is honest — about item 0.
		await r.hand_press(() => r.hand.bar_skip())
		r.wake()
		await r.flush()

		// **the new item starts at its own zero** — the old body's second is not the
		// row's, whatever the arrival order was.
		assert.equal(bed_of(r).index, 1)
		assert.equal(bed_of(r).position, 0, "the skip's own second stands")
		assert.equal(get(sound).id, "sopa_lirun")
		assert.equal(get(sound).position, 0, "and the new track starts at its beginning, not at the old one's end")
	},
)
