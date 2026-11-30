/**
 * **The box's merge laws, replayed in one page** (`docs/vidni.md` §7.1, §7.2) —
 * the fake's half of the three rules the real box keeps
 * (`slepau/chunk/src/db/cue.rs::Cues::apply` and its own cell
 * `the_three_merge_laws_a_page_must_keep`).
 *
 * The fake is a second implementation of the merge, so a room cell can go green
 * over a room the box would refuse. The three rules it had drifted on:
 *
 * 1. **an `until` change re-lists the room** — a reel's hold is a fact every
 *    picker's copy of the row carries (it is in `Cues::listed`'s fold, the row
 *    without the box's stamps), so the box re-lists the roster for it; the fake
 *    left it out of its roster comparison and stayed silent.
 * 2. **a refused act does not advance the box's clock** — the fake stepped its
 *    logical clock before the refusals, so an act nothing accepted made every
 *    row a tick older; and it wrote the earlier groups of a refused act before
 *    the group that refused it.
 * 3. **a redelivery does not re-stamp** — the same words again is silent and
 *    the row's `at` stands.
 *
 * The same three statements are asserted on the box's own side in `cue.rs`, in
 * the cell named above, so neither implementation can drift alone.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { SCREEN, HAND, room } from "./room.js"

/** Every roster notice the box delivered — the picker's own list moving. It
 *  carries the list now (`slepau/chunk/src/socket.rs`), so it is a value frame. */
const roster_notices = (r) =>
	r.box.delivered.filter((frame) => frame.resource === "stage" && "value" in frame).length

test("the box's three merge laws, replayed in one page", async (t) => {
	const r = room()
	t.after(() => r.close())
	await r.flush()

	// a film whose clock is a real device sample: `sampled_at` is what an
	// `until` is judged against (`Show::validate`)
	r.box.write(SCREEN, {
		at: 1,
		by: HAND,
		show: { record: "babab_dafilm", kind: "video", index: 0, position: 0, duration: 90, playing: false, sampled_at: 1_000 },
	})
	await r.flush()

	// **1. an `until` change is a choice** — a reel's hold moving is a fact the
	// picker's copy carries, so the box re-lists the roster for it
	const before = roster_notices(r)
	r.box.write(SCREEN, { at: 2, by: HAND, show: { until: 2_000 } })
	await r.flush()
	assert.equal(r.box.row(SCREEN).show.until, 2_000, "the hold is on the row")
	assert.equal(roster_notices(r), before + 1, "an `until` change re-lists the room")

	// **2. a refused act does not advance the box's clock, and lands nothing** —
	// this `until` ends before the film's own sample
	const age = r.box.row(SCREEN).age_ms
	const name = r.box.row(SCREEN).name
	const before_refusal = r.box.row(SCREEN).at
	r.box.write(SCREEN, { at: 3, by: HAND, name: "Half a name", show: { until: 500 } })
	await r.flush()
	assert.equal(r.box.row(SCREEN).show.until, 2_000, "the refused patch changed nothing")
	assert.equal(r.box.row(SCREEN).name, name, "and the group before the refusal did not half-land either")
	assert.equal(r.box.row(SCREEN).age_ms, age, "the box's own clock did not step for an act it refused")
	assert.equal(r.box.row(SCREEN).at, before_refusal, "and the row's stamp stands")

	// **3. a redelivery does not re-stamp** — the same words again are silent,
	// and the row's own `at` (the box's stamp) is the one the first landing got
	const one = { at: 4, by: HAND, name: "Kitchen" }
	r.box.write(SCREEN, one)
	await r.flush()
	const restamped = r.box.row(SCREEN).at
	const accepted = r.box.accepted.length
	r.box.write(SCREEN, one)
	await r.flush()
	assert.equal(r.box.accepted.length, accepted + 1, "the box heard it once")
	assert.equal(r.box.accepted.at(-1).applied, false, "and answered that it changed nothing")
	assert.equal(r.box.row(SCREEN).at, restamped, "a redelivery does not re-stamp the row")
})
