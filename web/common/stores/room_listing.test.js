/**
 * **A write re-lists the roster when the picker would draw something different**
 * (`docs/vidni.md` §7.1) — the box half of *one write, one ask*
 * (`apps/chunk/store.test.js` is the page half).
 *
 * `slepau/chunk/src/db/cue.rs::Cues::apply` re-lists on `before != listed(now)`
 * over **the row a picker draws with the box's stamps left out**
 * (`db/cue.rs::drawn`). Three statements, and the third is the one a tempting
 * shortcut gets wrong:
 *
 * - **a seek's write re-lists it**: an intent names a second, the picker's clock
 *   jumps to it, and this is why the page's old shortcut existed at all;
 * - **a beat's write re-lists it**: the device's own sample moves the clock a
 *   picker draws, and the ping is also what keeps a playing screen inside the
 *   hand's fresh window;
 * - **a write that only re-stamped a group does not**: the box stamped the row
 *   again and no picker could see a difference. A fold over the served `age_ms`
 *   (recomputed on every answer) or over a merge stamp (`at`) would re-list here
 *   — one duplicate turned into a steady stream.
 *
 * One room, one file: a page's stores outlive a room (`./room.js`), and a second
 * room in one process would be read by the first room's screen.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { HAND, room } from "./room.js"
import { screens$ } from "./hand.js"

/** Every roster notice the box delivered — the picker's own list moving. The
 *  notice **carries the list** (`slepau/chunk/src/socket.rs`), so it is a value
 *  frame and no longer a bare ping; a read answer has the same shape, which is
 *  why the baseline is taken after the room's boot read. */
const roster_notices = (r) =>
	r.box.delivered.filter((frame) => frame.resource === "stage" && "value" in frame).length

/** The list the last roster notice carried — what a picker drew. */
const roster_value = (r) =>
	r.box.delivered.filter((frame) => frame.resource === "stage" && "value" in frame).at(-1).value

/** Every notice of one screen's row — `stage/<device>`, the writer's own door:
 *  the row rides the notice now, so it is a value frame and no longer a bare ping
 *  (`slepau/chunk/src/socket.rs`). */
const row_notices = (r, device) =>
	r.box.delivered.filter((frame) => frame.resource === `stage/${device}` && "value" in frame).length

test("a seek's write re-lists the roster once, a beat's does, and a re-stamp's does not", async (t) => {
	const r = room()
	t.after(() => r.close())
	await r.flush()
	// **a screen this room's device half does not hold** (`room()`'s screen watches
	// its own row only), so every frame below is the box's own rule and never a
	// device echoing an act it was handed
	const device = "sala_tv"
	r.box.write(device, {
		at: 1_000,
		by: HAND,
		bed: { kind: "album", source: "album:k", index: 0, position: 0, duration: 242, playing: true },
	})
	await r.flush()
	assert.equal(r.box.row(device).bed.playing, true, "the screen is up and playing")
	const picker = () => get(screens$).find((row) => row.device === device)

	// **a hand's seek is a fact a picker draws**: the second jumps, and the box
	// re-lists the roster exactly once — the reason the page's old shortcut
	// existed, now said by the owner of the answer
	const seeked = roster_notices(r)
	r.box.write(device, { at: 2_000, by: HAND, bed: { position: 90 } })
	await r.flush()
	assert.equal(r.box.row(device).bed.position, 90, "the room moved to the seek's second")
	assert.equal(roster_notices(r), seeked + 1, "a seek re-lists the roster exactly once")
	assert.equal(picker()?.bed.position, 90, "and the picker's copy carries the seek's second")
	assert.deepEqual(roster_value(r), r.box.roster(), "the notice carries the list a read would answer")

	// **a beat is too**: the device's own sample moved the clock a picker draws
	const beat = roster_notices(r)
	r.box.write(device, {
		at: 3_000,
		by: device,
		bed: { position: 105, sampled_at: 3_000, duration: 242, playing: true },
	})
	await r.flush()
	assert.equal(roster_notices(r), beat + 1, "a beat re-lists the roster exactly once")
	assert.equal(picker()?.bed.position, 105, "and the picker heard the beat")

	// **a write that changed nothing a picker draws is silent**: the same words
	// again under a new stamp — the box stamps the row again (the fake's clock
	// steps once per act) and no picker could see a difference. A fold over
	// `age_ms` or a group's `at` would re-list here, which is the trap.
	const stood = r.box.row(device).bed
	const still = roster_notices(r)
	const rows_before = row_notices(r, device)
	r.box.write(device, {
		at: 4_000,
		by: HAND,
		bed: {
			position: stood.position,
			sampled_at: stood.sampled_at,
			duration: stood.duration,
			playing: stood.playing,
		},
	})
	await r.flush()
	assert.equal(row_notices(r, device), rows_before + 1, "the row was noticed again")
	assert.equal(roster_notices(r), still, "and no roster notice: no picker could see it")
})
