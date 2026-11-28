/**
 * **The drawing's own sample** (`docs/vidni.md` §7.1) — the start's first word,
 * as the room's own row sees it.
 *
 * `echo()` is held silent while a drawing is starting (`screen.js::starting`),
 * because the element is played from zero and a sample taken in that window would
 * write second zero over the second this page reloaded at. But the echo at the end
 * of the start — *the drawing's own sample, after its seek* — was silenced by the
 * same counter, and it is the one that reports where the start left the element.
 * So a cast's row had no anchor at all (`sampled_at: 0` is an *intent*, which a bar
 * may not tick from) until a later sound change or the 15 s beat, and a hand read a
 * clock the room had never said.
 *
 * The counter belongs to an echo *inside* the start — the element's own `play`, a
 * seek the start applies — and never to the one that reports the start's result.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { SCREEN, room } from "./room.js"

const ITEMS = [
	{ id: "kama_tulip", title: "Kama", artist: "Ana", duration: 190 },
	{ id: "sopa_lirun", title: "Sopa", artist: "Ana", duration: 120 },
]

const FACTS = {
	kama_tulip: { kind: "audio", name: "Kama" },
	sopa_lirun: { kind: "audio", name: "Sopa" },
}

const bed_of = (r) => r.box.row(SCREEN).bed

test("a drawing's own sample is the start's first word", async (t) => {
	const r = room({
		facts: FACTS,
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }],
	})
	t.after(() => r.close())
	r.element()
	await r.flush()
	r.play_list({ kind: "playlist", key: "playlist:ruben/p1", title: "Kitchen list", items: ITEMS, index: 0 })
	await r.flush()

	const bed = bed_of(r)
	assert.equal(bed.index, 0)
	assert.equal(bed.playing, true)
	assert.equal(bed.position, 0, "the start leaves the element at its own zero")
	assert.ok(bed.sampled_at > 0, "the drawing's own sample anchors the row")
	assert.equal(r.box.row(SCREEN).by, SCREEN, "the page that holds the element is the row's author")
	assert.ok(
		r.box.accepted.some((one) => one.device === SCREEN && one.act.bed?.sampled_at > 0),
		"a sample, written as an act",
	)
})

/** A record no other cell in this file plays — the store's answer is the page
 *  session's, so a record already read is not a second ask's proof. */
const LONE = "balu_tenov"

const LONE_FACTS = { [LONE]: { kind: "audio", name: "Balu" } }

test("a record the room draws is asked for its facts once", async (t) => {
	// **one ask per record per page session** (`@stores/facts`): the cast's row is
	// drawn, cancelled by the newest row and drawn again (`screen.js::draw_bed`'s
	// re-drive), and a second cast of the same record is the same drawing — so the
	// drawing re-reads the record while the door behind it should not open twice.
	const r = room({ facts: LONE_FACTS })
	// the room's own fake box is this page's whole `fetch`; the cell wraps it to
	// count the door (`room_played.test.js`'s shape) and puts it back before
	// `close` restores the page's own
	const box = globalThis.fetch
	const asked = []
	t.after(async () => {
		globalThis.fetch = box
		await r.close()
	})
	globalThis.fetch = (url, init) => {
		asked.push(String(url))
		return box(url, init)
	}
	const door = () => asked.filter((url) => url.endsWith(`/kurji/kurji/${LONE}/facts`)).length
	r.element()
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()

	await r.hand_press(() => r.hand.cast(SCREEN, "play", { record: LONE, kind: "audio" }))
	await r.flush()
	assert.equal(bed_of(r).record, LONE, "the cast is the bed")
	assert.equal(door(), 1, "one record, one ask — the drawing's re-read is the store's answer")

	// **the same record again is the answer already held**: a hand sending the
	// record it already cast asks nothing new of the box
	await r.hand_press(() => r.hand.cast(SCREEN, "play", { record: LONE, kind: "audio" }))
	await r.flush()
	assert.equal(door(), 1, "the session's word, not a second door")
})
