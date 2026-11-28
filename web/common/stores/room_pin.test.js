/**
 * **A pinned film is the idle, not the show** (`docs/vidni.md` §7.1, §7.5) — a
 * screen's presentation channel drawing its pin, and the clock it owes the row.
 *
 * The bug this pins: a video pin puts the device's *drawing* on `stage.show` as
 * `{mode: "video"}`, so `screen.js::echo` treated it as a film and wrote a
 * `show` clock into a row whose `show` is `null` — a show with neither a record
 * nor a list, which the box refuses (`slepau/chunk/src/db/cue.rs::Show::validate`)
 * — and a refusal drops the **whole** act, the screen's own liveness and its bed
 * sample with it. A pin is what a screen does when nobody casts; the row's `show`
 * is the room's, and a device states a `show` clock only for the body the row
 * names (the same rule `bed.body`/`show.body` guard, §7.1).
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { act_of } from "../../apps/talebox/cue.js"
import { HAND, SCREEN, room } from "./room.js"

const FACTS = { babab_dafilm: { kind: "video", name: "A film" } }

test("a pinned video is the idle: the screen states no `show` clock for it", async (t) => {
	const r = room({ facts: FACTS })
	t.after(() => r.close())
	await r.flush()

	// **a hand pins the screen to a video** (§7.5): which idle a screen shows is
	// a hand's act; the drawing of it is the device's
	const before_pin = r.box.accepted.length
	r.box.write(SCREEN, act_of("pin", { at: Date.now(), by: HAND, home: { record: "babab_dafilm", kind: "video" } }))
	await r.flush()
	assert.equal(r.box.row(SCREEN).idle.record, "babab_dafilm")
	assert.equal(r.box.row(SCREEN).show, null, "a pin is the idle, and the show group stays null")

	// …and the screen draws it on **the idle channel** (§7.5): the pin is the floor,
	// a film, with the one film element, playing — not a show, which is the row
	// group the box refuses to hold for it
	assert.equal(get(r.screen.showing$).idle.mode, "video", "the idle is drawn on the floor")
	assert.equal(get(r.screen.showing$).show, null, "…and never on the show channel")
	assert.equal(get(r.screen.present$).playing, true, "…and it is playing")

	// **the screen's own word lands**: its liveness is a newer stamp on the row,
	// over a show that is still nothing. With a `show` clock in the act the box
	// refuses the whole write, so the screen would stop answering while its pin
	// played on
	assert.ok(
		r.box.accepted.length > before_pin + 1,
		"the screen's own sample after the pin was accepted, not refused with a show it does not hold",
	)
	assert.equal(r.box.row(SCREEN).show, null, "the box still holds no show")
	assert.equal(
		r.box.accepted.some((one) => one.act.show && !one.act.show.record && !one.act.show.list),
		false,
		"no act the box took named an empty show",
	)
})
