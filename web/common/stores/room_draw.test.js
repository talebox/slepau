/**
 * **The row a page draws** (`docs/vidni.md` §7.1, §7.2) — the three readings a
 * hand's page holds beside one row, pinned over the fake box: the act still on
 * the glass, the box's answer to this page's own write, and the roster's row.
 *
 * They are one function now (`cue.js::drawn_row`), and they were three spellings
 * before (`pressed_row`, `rows_with`, and the `answered` map's own comparison in
 * `@stores/screens`). What no unit cell could prove is the *order*: a projection
 * only exists between a press and its answer, and the answer's rank only exists
 * between the answer and the roster's catch-up. Both are arrival orders, and
 * arrival order is the fake box's whole job (`./room.js`), so this cell walks
 * the wire frame by frame (`box.step`) instead of draining it.
 *
 * **One room, one script** (`./room.js`: a page's stores outlive a room, and the
 * roster is a page's). The three readings are three moments of one press and the
 * screen's own act after it, which is the order they happen in.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { STAGE_BEAT_MS } from "../../apps/talebox/cue.js"
import { HAND, SCREEN, room } from "./room.js"
import { device$ } from "./pose.js"

const ITEMS = [
	{ id: "kama_tulip", title: "Kama", artist: "Ana", duration: 190 },
	{ id: "sopa_lirun", title: "Sopa", artist: "Ana", duration: 120 },
	{ id: "tavi_ken", title: "Tavi", artist: "Ana", duration: 90 },
]

const FACTS = {
	kama_tulip: { kind: "audio", name: "Kama" },
	sopa_lirun: { kind: "audio", name: "Sopa" },
	tavi_ken: { kind: "audio", name: "Tavi" },
}

const SESSION = {
	kind: "playlist",
	key: "playlist:ruben/p1",
	title: "Kitchen list",
	items: ITEMS,
	index: 0,
}

/** The picker's row for the screen — what a hand's page draws (`screens$`).
 *  `screens$` never offers a page itself, and this room's one page is the
 *  *screen* until it says otherwise, so the reading names the page as the hand
 *  for the length of one synchronous read: the same fact `room.as_hand` writes,
 *  without turning the device half off (no frame of the wire this cell reads is
 *  the device's, and a pose flip would queue one for every read). */
const drawn_of = (r) => {
	const was = get(device$)
	device$.set(HAND)
	try {
		return get(r.hand.screens$).find((row) => String(row?.device) === SCREEN)
	} finally {
		device$.set(was)
	}
}

test("a press is drawn, the answer outranks the roster, and a newer row outranks the answer", async (t) => {
	const r = room({
		facts: FACTS,
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }],
	})
	t.after(() => r.close())
	const el = r.element()
	await r.flush()
	r.play_list(SESSION)
	await r.flush()
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 30
	el.fire("timeupdate")
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	const before = drawn_of(r)
	assert.equal(before.bed.index, 0, "the roster's row is the one the press is made against")

	// ── the act: a press is on the glass before the box answers ──────────────
	// the hand's own act is projected over the row it read (`drawn_row`'s `drawn`
	// half), so the glass moves at the speed of the press, not of the television
	await r.hand_press(() => r.hand.bar_skip())
	const drawn = drawn_of(r)
	assert.equal(drawn.bed.index, 1, "the act is drawn at the speed of the press")
	assert.equal(drawn.bed.playing, true)
	assert.equal(drawn.by, HAND, "the glass shows the presser's word until the row has heard it")
	assert.equal(drawn.bed.at, before.bed.at, "a drawing never invents the box's stamp")
	assert.equal(r.box.row(SCREEN).bed.index, 0, "…and the box has not been asked yet")

	// ── the answer: deliver exactly the write, and it outranks the roster ─────
	r.box.step()
	const answer = r.box.row(SCREEN)
	assert.equal(answer.bed.index, 1)
	const answered = drawn_of(r)
	assert.equal(answered.bed.index, 1)
	assert.equal(answered.bed.at, answer.bed.at, "the answer is drawn over the older roster row")
	// …and the claim's own row is the same fold at one row: it has not heard the
	// `stage/{device}` answer yet, and it already draws the presser's answer
	assert.equal(r.claimed().stage.bed.index, 1)
	assert.equal(r.claimed().stage.bed.at, answer.bed.at)

	// ── the act has landed: its own stamp makes the projection a no-op ───────
	// the rest of the room arrives (`stamps` came with the answer), and the row
	// the box answered is the row drawn — nothing steps twice
	await r.flush()
	assert.equal(drawn_of(r).bed.index, 1, "the row the box answered is the row drawn")
	assert.equal(r.box.row(SCREEN).bed.index, 1)
	assert.equal(r.claimed().stage.bed.index, 1)

	// ── the newer row: the roster catches up, and the stale answer loses ─────
	// **the screen moves on by itself**: its own `skip` is a newer act, and it
	// chose a place, so the box re-lists the roster — the row that reaches this
	// page now is newer than the answer, and the answer must not be drawn back.
	// The wait is on *what the room holds* (the index), not on an author: the
	// device's beat re-lists the roster too (its clock is a fact a picker draws),
	// so a row with the device's `by` arrives before the skip lands.
	r.screen.skip()
	for (let frame = 0; frame < 16 && drawn_of(r)?.bed.index !== 2; frame++) r.box.step()
	const latest = drawn_of(r)
	assert.equal(latest.bed.index, 2, "the roster caught up and carries the device's own act")
	assert.equal(latest.by, SCREEN, "…and it is the device's row, not the presser's projection")
	assert.ok(latest.bed.at > answer.bed.at, "…and it outranks the answer it was pressed past")

	// **let the room finish drawing before it closes**: the screen's own act is
	// still a fetch and a start away, and a promise left in the air would echo
	// into a wire the teardown has already taken away
	await r.flush()
})

test("a picker wears no press nobody took either: the lost act is not drawn at another screen", async (t) => {
	// **The lost-flight pair, from the picker's side** (`docs/vidni.md` §7.2). The
	// cell above folds one row for the presser; `screens$` folds the *same* act into
	// every other screen's row (`cue.js::drawn_rows` over `acts`), so a picker's row
	// would wear a press the box never took — and its glyph would deny the card's
	// own sentence (*the screen didn't take it*). The roster obeys the claim's one
	// deadline instead: an act past the beat is marked lost and the row drawn is the
	// row the box holds.
	const r = room({
		facts: FACTS,
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }],
	})
	t.after(() => r.close())
	const el = r.element()
	await r.flush()
	r.play_list(SESSION)
	await r.flush()
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 30
	el.fire("timeupdate")
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	// **a paused screen**, so the press below wants a state the box does not hold
	await r.hand_press(() => r.hand.cast(SCREEN, "pause"))
	await r.flush()
	assert.equal(drawn_of(r).bed.playing, false, "the picker draws the box's paused bed")
	// ── in flight: the picker draws the press at once ────────────────────────
	await r.hand_press(() => r.hand.bar_toggle())
	assert.equal(drawn_of(r).bed.playing, true, "the press is drawn at another screen too")
	assert.equal(r.box.row(SCREEN).bed.playing, false, "…and the box has not been asked")
	// ── lost: one beat with no answer, and the row goes back to the box's ────
	const real = Date.now
	Date.now = () => real() + STAGE_BEAT_MS + 1
	t.after(() => (Date.now = real))
	// a roster repaint (`screens$::push`) is what marks the flight lost, and a
	// pose flip is one: `drawn_of` reads the row across it
	const lost = drawn_of(r)
	assert.equal(lost.bed.playing, false, "a press nobody took is not drawn at another screen")
	assert.equal(lost.bed.index, 0, "…nor does it move the picker's row")
	assert.equal(lost.bed.at, r.box.row(SCREEN).bed.at, "…and it invents no stamp of its own")
	Date.now = real
})
