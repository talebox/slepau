/**
 * **What a press costs the wire** (`docs/vidni.md` §7.1, §7.2) — the room's
 * half of the owner's trace, 2026-11-30: one pause in devtools, four reads for
 * state the notices had already carried. Two were the box's bare pings
 * (`c92b38d9` made the row and the roster notices carry their answers); the two
 * left were the page's own:
 *
 * - the door asked the roster on every press (`screen_door.js::take` →
 *   `refresh_screens`), and a press that casts now has that answer in its own
 *   write's two notices;
 * - the picker read each screen's row (`hand.js::watch_holders`), and a claim
 *   asked the row it sat on (`hand.js::open_claim`) — the roster's notice
 *   already carries every row.
 *
 * **A pick with no cast is the one case the ask is for** (the audit's finding):
 * it sends nothing, so no notice follows it, and the roster it is about to
 * offer is the one list a stale page can get wrong. That refresh stays.
 *
 * `room.js` counts the page's reads per resource (`reads_of`) and the replies
 * the box made (`replies`), so a cell can say a press's whole budget.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { act_of } from "../../apps/talebox/cue.js"
import { HAND, SCREEN, room } from "./room.js"
import { screen_door } from "./screen_door.js"

const ITEM = { id: "kama_tulip", title: "Kama", artist: "Ana", duration: 190 }
const ITEMS = [ITEM, { id: "sopa_lirun", title: "Sopa", artist: "Ana", duration: 200 }]
const FACTS = {
	kama_tulip: { kind: "audio", name: "Kama" },
	sopa_lirun: { kind: "audio", name: "Sopa" },
}

/** Every value frame the box delivered for a resource — a notice that carried
 *  its answer (`slepau/chunk/src/socket.rs`). */
const values = (r, resource) =>
	r.box.delivered.filter((frame) => frame.resource === resource && "value" in frame).length

/** **A screen playing a list, and a hand on it** — the state the owner's pause
 *  was made in. The pick's own attach/flush is the setup; the cell below starts
 *  counting after it. */
async function staged(t) {
	const r = room({
		facts: FACTS,
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }],
	})
	t.after(() => r.close())
	const el = r.element()
	await r.flush()
	r.play_list({
		kind: "playlist",
		key: "playlist:ruben/p1",
		title: "Kitchen list",
		items: ITEMS,
		index: 0,
	})
	await r.flush()
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 40
	el.fire("timeupdate")
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	return r
}

test("one pause: one write, one reply, one row value, one roster value, and no read", async (t) => {
	const r = await staged(t)
	await r.as_hand(async () => {
		const before = {
			reads: r.box.reads.length,
			acts: r.box.accepted.length,
			replies: r.box.replies(),
			row: values(r, `stage/${SCREEN}`),
			roster: values(r, "stage"),
		}

		// **the owner's pause** — a hand at a screen that is playing; the press is
		// the one act, and the box answers with the row and re-lists the picker
		const pressed = r.hand.bar_toggle()
		r.box.flush()
		await r.settle()
		r.box.flush()
		await r.settle()
		await pressed
		assert.equal(r.box.row(SCREEN).bed.playing, false, "the pause landed")

		assert.equal(r.box.accepted.length - before.acts, 1, "one write")
		assert.equal(r.box.replies() - before.replies, 1, "one reply")
		assert.equal(values(r, `stage/${SCREEN}`) - before.row, 1, "one row value — the writer's own notice")
		assert.equal(values(r, "stage") - before.roster, 1, "one roster value — the write's re-list")
		assert.equal(r.box.reads.length, before.reads, "no read: every answer came by push")
	})
	// **and the value the roster notice carried is the list a read would answer**
	const notice = r.box.delivered.filter((frame) => frame.resource === "stage" && "value" in frame).at(-1)
	assert.deepEqual(notice.value, r.box.roster(), "the notice is the read's answer")
})

test("a pick with a cast asks nothing — its own notices are the answer", async (t) => {
	// **a pick that casts**: the write's own notices carry the row and the list
	const r = room({
		facts: FACTS,
		playlists: [{ id: "ruben/p2", name: "Kitchen list", tracks: [ITEM.id] }],
	})
	t.after(() => r.close())
	r.element()
	await r.flush()
	r.play_list({ kind: "playlist", key: "playlist:ruben/p2", title: "Kitchen list", items: [ITEM], index: 0 })
	await r.flush()
	const door = screen_door()
	t.after(() => door.let_go())
	await r.as_hand(async () => {
		const reads = r.box.reads.length
		door.take(SCREEN, { cast: true, carry: false })
		// the press's write is the answer to its own ask; its reply needs the room
		// drained, so the promise is not awaited inside the hand's turn
		void r.hand.cast(SCREEN, "pause").catch(() => {})
		assert.equal(r.box.reads.length, reads, "a cast answers its own press: no read")
	})
	await r.flush()
	assert.equal(r.box.row(SCREEN).bed.playing, false, "the cast landed and its notices were the answer")
})

test("a pick with no cast asks the list, never the row", async (t) => {
	// **a pick with no cast**: nothing is sent, so the roster is the one ask —
	// and the row still comes from the roster, not from a read of its own
	const r = room({})
	t.after(() => r.close())
	r.element()
	await r.flush()
	r.box.write(SCREEN, act_of("name", { at: Date.now(), by: SCREEN, name: "Kitchen" }))
	await r.flush()
	const door = screen_door()
	t.after(() => door.let_go())
	await r.as_hand(() => {
		const roster = r.box.reads_of("stage")
		const row = r.box.reads_of(`stage/${SCREEN}`)
		door.take(SCREEN) // a pick with nothing to send
		assert.equal(r.box.reads_of("stage") - roster, 1, "the picker's list is the one refresh")
		assert.equal(r.box.reads_of(`stage/${SCREEN}`), row, "the row came with the roster: no read")
	})
})

test("a picker's holds read the roster's rows, not a stage read per screen", async (t) => {
	const r = await staged(t)
	// the panel's holder watch (`hand.js::watch_holders`) opens one reading per
	// listed screen; the roster notice already carried every row, so none of
	// them asks
	const reads = r.box.reads_of(`stage/${SCREEN}`)
	await r.as_hand(() => {
		r.hand.watch_holders([SCREEN])
		assert.equal(
			r.box.reads_of(`stage/${SCREEN}`),
			reads,
			"a hold starts from the row the roster carried",
		)
		r.hand.watch_holders([])
	})
})
