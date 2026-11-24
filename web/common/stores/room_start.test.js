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
