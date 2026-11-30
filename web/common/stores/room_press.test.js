/**
 * **One state, one answer — the bar's road and the room's, side by side**
 * (`docs/vidni.md` §7.2, §7.3). The presses are two roads (`@stores/hand`'s
 * `bar_*` writes a cue at the screen; `@stores/screens::screen_press` presses
 * locally) over **one fold** (`./press.js::press_act`), and this file is the
 * cell that holds them together: for one real room, it builds the hand's own
 * state (`@stores/bar::bar$` → `press.js::bar_state`) and the screen's
 * (`screen.js::press_state`), asks both, and requires the same decision — then
 * presses a few of them for real and reads the row.
 *
 * **The bug the table exists for** (the owner, 2026-12-02: *"why isn't the
 * behaviour of prev/next in the screen's sound over a picture the same as the
 * pose taking the full screen"*): the bar's ⏮ had no ten-second rule, so at 1:30
 * into a song it named the item before, while the room's ← restarted the song.
 * The headline cell below presses both roads at 1:30 and reads the row.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { act_of } from "../../apps/talebox/cue.js"
import { CLOCK_TICK_MS, LOST_SAID, PENDING_SAID, STAGE_BEAT_MS, pending_said } from "../../apps/talebox/cue.js"
import { bar_state, press_act } from "./press.js"
import { screens$ } from "./hand.js"
import { HAND, SCREEN, room } from "./room.js"
import { sound } from "./sound.js"

const ITEMS = [
	{ id: "kama_tulip", title: "Kama", artist: "Ana", duration: 190 },
	{ id: "sopa_lirun", title: "Sopa", artist: "Ana", duration: 120 },
]

const FACTS = {
	kama_tulip: { kind: "audio", name: "Kama" },
	sopa_lirun: { kind: "audio", name: "Sopa" },
	pic_1: { kind: "raster", name: "A picture" },
	babab_dafilm: { kind: "video", name: "A film" },
}

const bed_of = (r) => r.box.row(SCREEN).bed

/** **A list per cell** — the harness's two rooms share one page's stores, and a
 *  device that draws the *same* list again in a second room keeps its first
 *  drawing (`screen.js::bed_drawn`); a fresh key is what makes each cell its own
 *  start, the way a real second screen would be. */
let lists = 0

/** **The room both cells read**: a playlist on the bed at `index`, the element
 *  at `position` s, the hand attached to the screen and both readings settled —
 *  so `r.bar()` and `r.screen.press_state()` describe one state. */
async function staged(t, { index = 0, position = 0, present = "", film = false, resolves = true } = {}) {
	const key = `playlist:ruben/p${++lists}`
	const r = room({
		facts: FACTS,
		playlists: resolves ? [{ id: key.slice("playlist:".length), name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }] : [],
	})
	t.after(() => r.close())
	const el = r.element()
	await r.flush()
	// **a cell that resolves nothing starts from an empty screen**: the page's
	// drawing of the room before this one would otherwise be the bed it names
	if (!resolves) {
		r.box.write(SCREEN, act_of("stop", { at: Date.now(), by: HAND }))
		await r.flush()
	}
	r.play_list({ kind: "playlist", key, title: "Kitchen list", items: ITEMS, index })
	await r.flush()
	el.duration = film ? 0 : 190
	el.fire("loadedmetadata")
	if (position) {
		el.currentTime = position
		el.fire("timeupdate")
	}
	if (present)
		r.box.write(SCREEN, act_of("present", { at: Date.now(), by: HAND, present, kind: film ? "video" : "raster" }))
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	return { r, el, key }
}

test("the lost-flight pair: the glyph and the sentence say one state, never two", async (t) => {
	// **#261's finding 7, named** (`docs/vidni.md` §7.2): the bar's glyph is
	// `channels_of`'s `playing`, drawn from the row the page **draws** — and a press
	// is projected on that row at once. Its sentence is `pending_said(pending_of(
	// …))`, derived from the row the box **holds**. So while an act nobody took kept
	// its projection, the glyph wore the **wanted** play and the sentence said *the
	// screen didn't take it* — one bar denying in words what its own button showed.
	// The fix is the drawing's (`hand.js`: `drawn_row` is handed no lost act): the
	// glass goes back to the heard row, and `bar_press` reads that state too.
	const { r } = await staged(t)
	const bar = () => r.bar()
	const sentence = () => pending_said(bar().pending)
	// **a paused screen**, so the press below starts something: the heard row is
	// the box's, and the projection is the only thing that moves
	await r.hand_press(() => r.hand.cast(SCREEN, "pause"))
	await r.flush()
	assert.equal(bar().playing, false, "the box says paused")
	assert.equal(sentence(), "", "nothing in flight, nothing said")
	// **in flight**: the wanted state on the glyph, and the sentence says it is on
	// its way — the pair a person reads as *the press went out*
	await r.hand_press(() => r.hand.bar_toggle())
	assert.equal(bar().playing, true, "the glyph shows the wanted play at once")
	assert.equal(sentence(), PENDING_SAID, "…and the sentence says it is sending")
	// **lost**: one beat with no answer. The projection goes, the glyph returns to
	// the state the box holds, and the sentence is the refusal — one state, twice
	const real = Date.now
	Date.now = () => real() + STAGE_BEAT_MS + 1
	t.after(() => (Date.now = real))
	await new Promise((done) => setTimeout(done, CLOCK_TICK_MS + 100))
	assert.equal(bar().playing, false, "no answer: the glyph is the screen's paused bed again")
	assert.equal(sentence(), LOST_SAID, "and the sentence says the screen didn't take it")
	// **the reverse never happens either**: the projection is what a press on the
	// glass reads, so the next press asks the state the glyph shows
	Date.now = real
});

/** **The two roads' answer for this one state** — and it must be one answer. */
const decided = (r, verb, opts) => {
	const bar = press_act(bar_state(r.bar()), verb, opts)
	const page = press_act(r.screen.press_state(), verb, opts)
	assert.deepEqual(bar, page, `${verb}: the bar and the room answer one way`)
	return page
}

/** move the element (and the row) to a second without a cast */
async function at(r, el, seconds) {
	el.currentTime = seconds
	el.fire("timeupdate")
	await r.flush()
}

test("bed only: ← at 2 s is the item before and at 0:40 this song's start — on both roads", async (t) => {
	const { r, el } = await staged(t, { index: 1, position: 2 })
	assert.equal(r.bar().index, 1, "the bar stands on the second item")
	assert.equal(r.bar().of, 2, "…and knows how long the list is")
	assert.equal(r.bar().transport, true)
	// **2 s in: the item before** — the owner's first ten seconds
	assert.deepEqual(decided(r, "prev"), { do: "skip", index: 0 })
	// **0:40 in: this song's `0:00`** — the bar's old answer (the item before) is
	// the bug this cell pins gone
	await at(r, el, 40)
	assert.deepEqual(decided(r, "prev"), { do: "start", channel: "bed" })
	// …and the clock the two states read is the same second
	assert.ok(Math.abs(r.bar().position - r.screen.press_state().position) < 1, "both roads read one clock")
})

test("a picture over a playing bed: the same two answers — the owner's own state", async (t) => {
	const { r, el } = await staged(t, { index: 1, position: 2, present: "pic_1" })
	assert.equal(r.bar().present?.record, "pic_1", "the picture is up over the bed")
	assert.equal(r.bar().transport, true, "…and the bed under it is still the transport")
	assert.equal(r.screen.press_state().transport, true)
	// **the picture changes nothing a bed's press decides** (§7.3): both ends of
	// the ten seconds are the bed's, and the bar and the room agree on each
	assert.deepEqual(decided(r, "prev"), { do: "skip", index: 0 }, "2 s in: the item before")
	await at(r, el, 90)
	assert.deepEqual(decided(r, "prev"), { do: "start", channel: "bed" }, "1:30 in: this song")
	assert.deepEqual(decided(r, "toggle"), { do: "toggle", channel: "bed" }, "the bed's play/pause under a still")
	assert.deepEqual(decided(r, "seek", { seconds: 30 }), { do: "seek", channel: "bed", position: 30 })
})

test("a list's first item: ← is 0:00 on both roads, never a wrap", async (t) => {
	const { r } = await staged(t, { index: 0, position: 2 })
	assert.deepEqual(decided(r, "prev"), { do: "start", channel: "bed" })
	assert.deepEqual(decided(r, "prev"), { do: "start", channel: "bed" }, "and it is not the previous item")
})

test("a list's last item: ⏭ asks for nothing on both roads", async (t) => {
	const { r } = await staged(t, { index: 1, position: 2 })
	assert.equal(r.bar().index, 1)
	assert.equal(r.bar().of, 2)
	assert.equal(decided(r, "skip"), null, "a list is not a ring (§7.9)")
})

test("a list the bar has not resolved (bar.of === 0): both roads ask nothing", async (t) => {
	// the row names the list, and its owner has nothing to resolve it with: this
	// page cannot say *2 of 9*, and an index nobody holds is a room that blanks
	const { r } = await staged(t, { resolves: false })
	assert.equal(r.bar().of, 0, "the bar has no length")
	assert.equal(decided(r, "skip"), null, "no next item is named")
	assert.equal(decided(r, "prev"), null, "…and no press at all while there is no body to move")
})

test("a film: ±10 s, and the bar and the room agree at each", async (t) => {
	const { r } = await staged(t, { present: "babab_dafilm", film: true })
	// **paused**, so the two roads read one second: a playing film's bar ticks on
	// the page's clock while the harness's element does not (a browser's would)
	r.box.write(SCREEN, act_of("present_toggle", { at: Date.now(), by: HAND, row: r.box.row(SCREEN) }))
	await r.flush()
	assert.equal(r.bar().film, true, "the bar knows the film owns the screen")
	assert.equal(r.screen.press_state().film, true, "…and so does the room's own state")
	assert.equal(r.bar().playing, false, "the film is paused")
	assert.deepEqual(decided(r, "skip"), { do: "step", seconds: 10 })
	assert.deepEqual(decided(r, "prev"), null, "a film at 0 has no −10 s")
	assert.deepEqual(decided(r, "toggle"), { do: "toggle", channel: "film" }, "the film's own play/pause")
	// **a film's unit is a second, not a song**: a seek at 1:30 would be a step, and
	// the same step on both roads — never the item before
	assert.deepEqual(decided(r, "seek", { seconds: 30 }), { do: "step", seconds: 30 })
})

test("a still over a stopped room: no transport, and neither road presses", async (t) => {
	const { r } = await staged(t, { index: 0, position: 0 })
	// tear the bed away and leave the picture: the screen is a still over nothing
	r.box.write(SCREEN, act_of("stop", { at: Date.now(), by: HAND }))
	await r.flush()
	r.box.write(SCREEN, act_of("present", { at: Date.now(), by: HAND, present: "pic_1", kind: "raster" }))
	await r.flush()
	assert.equal(r.bar().transport, false, "a still is words, not a clock")
	assert.equal(r.screen.press_state().transport, false)
	for (const verb of ["toggle", "prev", "skip"]) assert.equal(decided(r, verb), null, verb)
})

test("a screen resting on a pinned idle: the home's flag, and neither road names the reel's next item", async (t) => {
	const { r, key } = await staged(t, { index: 0, position: 0 })
	// **a pin is the home** (§7.5), and the reel it shows advances on its own
	// clock (`advance_reel`): the room's state carries the home's flag, the bar
	// cannot (a pin empties the bed, so it names no list to step)
	r.box.write(SCREEN, act_of("pin", { at: Date.now(), by: HAND, home: { kind: "reel", source: key } }))
	await r.flush()
	assert.equal(r.screen.press_state().pin, true, "the room knows its home is a pinned list")
	assert.equal(bar_state(r.bar()).pin, false, "…and the bar cannot name a home's list")
	assert.equal(decided(r, "skip"), null, "the reel's next item is the device's own clock, not a press")
	assert.equal(decided(r, "prev"), null)
})

test("the headline: ← at 1:30 restarts this song — the bar and the room press the same row", async (t) => {
	const { r, el } = await staged(t, { index: 1, position: 90 })
	assert.equal(bed_of(r).index, 1)
	// **the bar's ⏮** (the owner's state: a playing bed, the bar on the phone)
	await r.hand_press(() => r.hand.bar_prev())
	await r.flush()
	assert.equal(bed_of(r).index, 1, "the bar did not jump to the item before")
	assert.equal(bed_of(r).position, 0, "it restarted this song")
	assert.equal(get(sound).position, 0)
	// **the room's own ←** on the same second
	await at(r, el, 90)
	assert.equal(bed_of(r).position, 90, "the row is a second and a half into the song again")
	assert.equal(r.screen.rewind() === null, false, "the room's arrow is a press")
	await r.flush()
	assert.equal(bed_of(r).index, 1, "and it does not jump either")
	assert.equal(bed_of(r).position, 0, "…it restarts the same song")
})

test("the last item's ⏭ is not written by either road", async (t) => {
	const { r } = await staged(t, { index: 1, position: 2 })
	const wrote = r.box.accepted.length
	await r.hand_press(() => r.hand.bar_skip())
	await r.flush()
	assert.equal(r.box.accepted.length, wrote, "the bar wrote no act")
	assert.equal(r.screen.skip(), null, "and the room's own arrow asks for nothing")
	await r.flush()
	assert.equal(r.box.accepted.length, wrote, "…and writes none either")
	assert.equal(bed_of(r).index, 1)
	assert.equal(bed_of(r).playing, true)
})

test("a hand's own press moves its own picker at once, with no read", async (t) => {
	// **The roster's notice reaches its writer** (`docs/vidni.md` §7.1,
	// `common/src/socket.rs::SocketCtx::broadcast`): a reply carries one row, a
	// picker draws the list — and a hand that pauses the screen it is on is
	// exactly who must see the picker say `paused`. The old box pinged the roster
	// bare; the page then asked and re-read the whole list. This cell pins the
	// value instead: one notice, carrying the list, and no read behind it.
	const { r } = await staged(t, { index: 1, position: 40 })
	const frames = () => r.box.delivered.filter((frame) => frame.resource === "stage")
	const before = frames().length
	await r.hand_press(() => r.hand.bar_toggle())
	// **drain as the hand** (`room.js::as_hand`): the page whose picker this is
	// reads the roster with its own device filtered out, and during `flush()` the
	// harness is the *screen* — so the hand's turn is when its list is drawn
	await r.as_hand(async () => {
		r.box.flush()
		await r.settle()
		r.box.flush()
		await r.settle()
	})
	assert.equal(bed_of(r).playing, false, "the press landed as a pause")
	const after = frames().slice(before)
	assert.equal(after.length, 1, "one roster notice for the press — a read would be a second frame")
	assert.ok("value" in after[0], "the roster's notice carries the list, not a bare ping")
	assert.deepEqual(after[0].value, r.box.roster(), "…the same list a read would answer")
	const row = await r.as_hand(() => get(screens$).find((one) => one?.device === SCREEN))
	assert.equal(row?.bed?.playing, false, "the hand's own picker shows the pause it made")
})
