/**
 * **The no-box clock** (`docs/offline.md`): a read that was told there is no
 * box waits longer before it asks again — 2 s → 5 → 15 → 30, capped — and
 * the first thing that answers puts the online cadence back at once.
 *
 * Driven by a fake shell whose `fetch` answers the way the core does with no
 * box (`503`, statusText `Offline`, its own sentence), so the cell that
 * matters — "a refusal the marker recognises is the one the clock steps
 * on" — runs over the real `fetchE` rejection rather than a hand-built one.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { NO_BOX_WAITS, no_box_wait, make_no_box } from "./backoff.js"

/** What the core answers a page request that reached no box
 * (`app/src/bridge.js`; `@utils/network`'s `is_offline`). */
const no_box = () =>
	new Response("Couldn't reach your family's boxes: nothing answered", {
		status: 503,
		statusText: "Offline",
	})

// The shell's transport is bound at module load, so the fake goes in first.
globalThis.__talebox__ = {
	version: 1,
	make_socket: () => undefined,
	fetch: async () => no_box(),
	pending: async () => ({ count: 0, resources: [], state: "offline" }),
	on_pending: () => () => {},
}
const { fetchE, is_offline } = await import("../../common/utils/network.ts")

test("the wait grows 2 s → 5 → 15 → 30, and the fourth is every one after it", () => {
	assert.deepEqual(NO_BOX_WAITS, [2000, 5000, 15000, 30000])
	assert.equal(no_box_wait(1), 2000, "the first refusal is the online beat's own next step")
	assert.equal(no_box_wait(2), 5000)
	assert.equal(no_box_wait(3), 15000)
	assert.equal(no_box_wait(4), 30000)
	assert.equal(no_box_wait(5), 30000, "and it never grows past the cap")
	assert.equal(no_box_wait(50), 30000)
	assert.equal(no_box_wait(0), 2000, "no refusals still asks from the fast cadence")
})

test("a refusal moves the clock out, and nothing automatic asks until it is due", () => {
	let t = 1_000_000
	const clock = make_no_box(() => t)
	assert.equal(clock.allowed(), true, "nothing refused yet: the online cadence")
	assert.equal(clock.left(), 0)

	assert.equal(clock.refused(), 2000)
	assert.equal(clock.allowed(), false)
	assert.equal(clock.left(), 2000)
	t += 1999
	assert.equal(clock.allowed(), false, "not a millisecond early")
	t += 1
	assert.equal(clock.allowed(), true, "the first wait is over")

	clock.refused()
	assert.equal(clock.left(), 5000)
	clock.refused()
	assert.equal(clock.left(), 15000)
	clock.refused()
	assert.equal(clock.left(), 30000)
	clock.refused()
	assert.equal(clock.left(), 30000, "capped: the wait is the same from the fourth on")
})

test("the first thing that answers is the fast cadence again, at once", () => {
	let t = 5_000
	const clock = make_no_box(() => t)
	clock.refused()
	clock.refused()
	clock.refused()
	t += 1
	assert.equal(clock.allowed(), false)
	clock.answered()
	assert.equal(clock.allowed(), true, "no wait survives a box answering")
	assert.equal(clock.left(), 0)
	assert.equal(clock.refusals(), 0)
	// …and the next refusal starts the ladder over rather than resuming it
	assert.equal(clock.refused(), 2000)
})

test("the clock steps on exactly the answer the offline marker names", async () => {
	const err = await fetchE("/kurji/facts/mine", { query: { limit: 5000 } }).catch((e) => e)
	assert.equal(is_offline(err), true, "the core's own 503, recognised")

	const clock = make_no_box(() => 0)
	assert.equal(clock.refused(), 2000, "a poll told 'no box' backs off")
	assert.equal(clock.allowed(), false)
	clock.answered()
	assert.equal(clock.allowed(), true, "a landed read afterwards resets it")
})
