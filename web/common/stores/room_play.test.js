/**
 * **The room, playing** (`docs/vidni.md` §7.1–§7.3, §7.9) — a fake box, the two
 * real halves of the screen store, and a list walked from a cast to the end of
 * its last track. No socket, no port, no timer outliving the test.
 *
 * One script, because a room is one: the device draws what the row names and
 * echoes its own clock, the element reaching its end moves the list on by
 * itself, a hand's press reaches the screen as an **act** (never a verb), and
 * the bar a hand reads is the screen's row — never the palm's own sound.
 *
 * **One process, one element** (`./room.js`'s note): the hand's own palm and the
 * screen's bed are `@stores/sound`'s one element here, so `attach`'s silence (it
 * pauses *the palm*) pauses the screen's sound too — until the next row the
 * device obeys. The presses below are that row, which is why the pauses and
 * plays are asserted on the element as well as on the row — and why they reach
 * the screen at all: a press goes to the *screen* only while the bar is the
 * screen's (`bar.remote`), which is the claim's reading.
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

const SESSION = {
	kind: "playlist",
	key: "playlist:ruben/p1",
	title: "Kitchen list",
	items: ITEMS,
	index: 0,
}

/** The bed as the box holds it — the state every surface reads. */
const bed_of = (r) => r.box.row(SCREEN).bed

test("a list plays, a track's end moves it on, and a hand presses the screen", async (t) => {
	const r = room({
		facts: FACTS,
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }],
	})
	t.after(() => r.close())
	const el = r.element()
	await r.flush()

	// **a cast is a `load` act** (`cue.js::act_of`): the hand names the list and
	// the item, and the device draws it — the row is the room, not a verb.
	r.play_list(SESSION)
	await r.flush()
	assert.equal(get(sound).id, "kama_tulip", "the bed's element holds the item the row names")
	assert.equal(get(sound).playing, true)
	assert.equal(bed_of(r).kind, "playlist")
	assert.equal(bed_of(r).source, "playlist:ruben/p1")
	assert.equal(bed_of(r).index, 0)
	assert.equal(bed_of(r).playing, true)
	assert.equal(get(r.screen.showing$).track.id, "kama_tulip", "the stage draws the item, not the index")

	// **the device's own clock is the element's** (§7.1): a length and a second
	// are said as one sample, and the page — not the box — carries the clock.
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 30
	el.fire("timeupdate")
	await r.flush()
	assert.equal(bed_of(r).position, 30)
	assert.equal(bed_of(r).duration, 190)
	assert.ok(bed_of(r).sampled_at > 0, "a sample says when it was read")
	assert.equal(r.box.row(SCREEN).by, SCREEN, "the page that holds the element is the row's author")

	// **a track that plays out moves the list on** (§7.9) — the device's act, not
	// a hand's: the list follows itself, and the new body starts at its own zero.
	el.end()
	await r.flush()
	assert.equal(bed_of(r).index, 1, "the screen advanced itself")
	assert.equal(bed_of(r).position, 0, "a new body starts at its own zero")
	assert.equal(bed_of(r).playing, true)
	assert.equal(r.box.row(SCREEN).by, SCREEN, "the skip is the device's own act")
	assert.equal(get(sound).id, "sopa_lirun", "and the element is on the new body")
	assert.equal(get(sound).playing, true)
	assert.ok(
		r.box.accepted.some((one) => one.device === SCREEN && one.act.bed?.index === 1),
		"a `skip` naming the index, written as an act",
	)

	// **attaching reads the screen** (§7.2): the bar is the screen's from the
	// first answer the box gives the claim — not from a press that would splice a
	// `device` into the one row the reading exists for (`hand.js::open_claim`).
	await r.as_hand(() => r.hand.attach(SCREEN))
	assert.equal(r.attached(), SCREEN, "the hand is on the screen at once")
	assert.equal(r.bar().pose, "landing", "and has nothing to draw a bar from yet")
	await r.flush()
	assert.equal(r.bar().pose, "bar", "the claim's own row is the bar's, with no press in between")
	assert.equal(get(r.hand.remote$).device, SCREEN)
	assert.equal(r.bar().id, "sopa_lirun", "the bar names the body the room moved to")
	assert.equal(r.bar().index, 1)
	assert.equal(r.bar().playing, true)

	// **a hand pauses, and the element is what pauses** (§7.1's one-clock pass:
	// the hand owns intent, the device owns the clock)
	await r.hand_press(() => r.hand.bar_toggle())
	await r.flush()
	assert.equal(bed_of(r).playing, false)
	assert.equal(get(sound).playing, false)
	assert.equal(r.bar().playing, false)
	await r.hand_press(() => r.hand.bar_toggle())
	await r.flush()
	assert.equal(bed_of(r).playing, true)
	assert.equal(get(sound).playing, true)

	// **a hand's seek is an intent and the device's echo is the sample**: the row
	// names the second with no anchor until the element is there, and then the
	// page re-anchors it (`screen.js::draw_bed`'s own echo)
	await r.hand_press(() => r.hand.bar_seek(90))
	await r.flush()
	assert.equal(get(sound).position, 90, "the element followed the hand's second")
	assert.equal(bed_of(r).position, 90)
	assert.ok(bed_of(r).sampled_at > 0, "and the page's own sample anchors it")

	// **the last track's end is the end of the list** (§7.3): the bed group is
	// emptied by name — nothing is paused at its end, nothing replays.
	el.duration = 120
	el.fire("loadedmetadata")
	el.end()
	await r.flush()
	assert.equal(bed_of(r).source, "", "the list is gone from the bed")
	assert.equal(bed_of(r).record, "")
	assert.equal(get(sound).id, "", "and the element let the body go")
	assert.equal(get(sound).playing, false)
})
