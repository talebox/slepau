/**
 * **A hold is an age, not a subtraction of two clocks** (`docs/vidni.md` §7.4,
 * §7.6) — the one place the campaign's one-clock rule was broken, kept as the
 * room cell that reads it off a bar.
 *
 * `(cue.js::holder_of)` used to answer with the **box's** merge stamp (`at`),
 * and its three readers — the claim's `spoke`, the picker's `holders$` and
 * `@stores/bar::attach$` — subtracted **this page's** `Date.now()` from it. A
 * box whose clock is behind the page (a phone a few minutes fast, a box set by
 * NTP from another room) made a hold look older than it was: `held by` vanished,
 * and the hand that was still driving the screen was told nothing and owed
 * nothing. The row already serves its own `age_ms` for exactly this
 * (`cue.js::age_of`), and `cue.js::seen_at` turns that age into the one
 * page-clock instant a hold may remember.
 *
 * The room is the place to prove it: the fake box stamps with its own clock, so
 * a cell can move the page's clock thirty-one minutes ahead and read the bar
 * the rule is drawn on. The old code answered `held_by: ""` here.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { SCREEN, room } from "./room.js"

const ITEM = { id: "kama_tulip", title: "Kama", artist: "Ana", duration: 190 }

test("a page clock thirty-one minutes ahead of the box does not expire a live hold", async (t) => {
	const r = room({
		facts: { kama_tulip: { kind: "audio", name: "Kama" } },
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: [ITEM.id] }],
	})
	const real_now = Date.now
	// one teardown for both: the page's clock is put back before the room closes,
	// so a failing cell leaves no shifted clock behind it
	t.after(async () => {
		Date.now = real_now
		await r.close()
	})
	r.element()
	await r.flush()
	r.play_list({ kind: "playlist", key: "playlist:ruben/p1", title: "Kitchen list", items: [ITEM], index: 0 })
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	assert.equal(r.bar().held_by, "", "the device's own row is nobody's hold")

	// **the page's clock jumps thirty-one minutes** — past authority, if a box
	// stamp were a page clock. The box's own age of the row is a millisecond.
	Date.now = () => real_now() + 31 * 60_000
	// another hand took the screen while this page's clock had already moved: the
	// row arrives *now*, with `age_ms` from the box, and the hold is live
	r.box.write(SCREEN, { at: real_now(), by: "tablet", name: "Taken" })
	await r.flush()

	assert.equal(r.bar().held_by, "tablet", "the hold is the box's age, and the box says it is a moment old")
	assert.equal(r.claimed().held_by, "tablet")
	assert.equal(r.claimed().quiet, false, "the screen is up: thirty-one minutes of a *box stamp's* age is not the row's age")
})
