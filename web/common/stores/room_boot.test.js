/**
 * **A screen that lands after a hand's cast does not pause it** (`docs/vidni.md`
 * §7.1) — the booting screen's first word.
 *
 * A page that has not read a row yet used to announce itself with a full clock:
 * `{position: 0, duration: 0, sampled_at, playing: false}`. When the hand's `load`
 * won the race (the box's answer to the screen's first read was *no row*, and the
 * cast landed before the screen's own act), that announcement was folded **over
 * the cast**: the row went `playing: false`, and the screen then obeyed its own
 * word and paused the element — a television that came up after a phone cast to it
 * stood still at zero.
 *
 * The rule is the one `heard` already keeps for a row it has not read: a device
 * cannot report a clock for a row it has not heard. So the first word is the
 * screen's **liveness** and nothing else — `{at, by, bed: {}}`, a group named and
 * no field of it changed — which is what puts the screen in the picker
 * (`slepau/chunk/src/db/cue.rs::Cues::apply`); every later word is a sample of a
 * body it has really heard.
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

test("a screen's first word is its liveness, never a clock over a hand's cast", async (t) => {
	const r = room({
		facts: FACTS,
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }],
	})
	t.after(() => r.close())
	r.element()
	// **the cast goes first**: the box answers the device's first read with *no
	// row*, and the screen's first act lands after the hand's — the arrival order
	// that made a booting television pause a song it had never heard of
	r.play_list({ kind: "playlist", key: "playlist:ruben/p1", title: "Kitchen list", items: ITEMS, index: 0 })
	await r.flush()

	assert.equal(bed_of(r).kind, "playlist", "the cast is what the row holds")
	assert.equal(bed_of(r).source, "playlist:ruben/p1")
	assert.equal(bed_of(r).playing, true, "and the screen's first word did not pause it")
	assert.equal(get(sound).id, "kama_tulip", "the screen drew the body the cast named")
	assert.equal(get(sound).playing, true, "and is playing it")
})
