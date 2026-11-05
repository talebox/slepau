import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { create_kinds, dims_of, final, probe } from "./lib/kinds.js"

const settle = () => new Promise((r) => setTimeout(r, 0))

/** A clock a cell can hold still, and a `later` that hands the retries back
 *  instead of setting them (a `node --test` run must not sit out 30 s). */
function clockwork() {
	let at = 0
	const pending = []
	return {
		now: () => at,
		later: (fn, ms) => pending.push({ fn, ms }),
		/** The waits the door has been handed since the last read, in order. */
		waits: () => pending.map((p) => p.ms),
		/** Take the oldest retry, and let its time pass. */
		run: () => {
			const p = pending.shift()
			if (!p) return
			at += p.ms
			p.fn()
		},
	}
}

test("a record is asked once, however many messages carry it", async () => {
	const asked = []
	const kinds = create_kinds(async (id) => {
		asked.push(id)
		return { type: "image/png", size: 512 }
	})
	kinds.want("a")
	kinds.want("a")
	kinds.want("") // a chip with no record yet has nothing to ask about
	kinds.want(undefined)
	await settle()
	assert.deepEqual(asked, ["a"])
	assert.deepEqual(get(kinds.kinds$), { a: { type: "image/png", size: 512 } })
	// …and a second view of the same record never asks again.
	kinds.want("a")
	await settle()
	assert.deepEqual(asked, ["a"])
})

test("a record the box said no to is remembered: a deleted file is not asked per message", async () => {
	const clock = clockwork()
	let asks = 0
	const kinds = create_kinds(
		async () => {
			asks++
			throw Object.assign(new Error("404 Not Found"), { status: 404 })
		},
		{ now: clock.now, later: clock.later },
	)
	kinds.want("a")
	await settle()
	kinds.want("a")
	await settle()
	assert.equal(asks, 1)
	assert.deepEqual(get(kinds.kinds$).a, { failed: true }, "the band reads this as the name's turn")
	assert.deepEqual(clock.waits(), [], "and nothing is on a clock for it")
})

/**
 * **A blip is not a verdict.** The owner's phone, one session, three times:
 * *Couldn't reach https://home.talebox.dev … No address associated with
 * hostname* — and every picture that HEAD was for stayed a file-name chip
 * until the app was killed. Nothing answered, so nothing was decided: the id
 * must stay re-askable, and the band must never be handed the `{failed: true}`
 * that reads as the name's turn.
 */
test("a record nothing answered for is asked again on the no-box cadence", async () => {
	const clock = clockwork()
	let asks = 0
	const kinds = create_kinds(
		async () => {
			asks++
			if (asks === 1) throw new TypeError("Failed to fetch") // no address, no box, no signal
			return { type: "image/jpeg", size: 9 }
		},
		{ now: clock.now, later: clock.later },
	)
	kinds.want("a")
	await settle()
	assert.deepEqual(get(kinds.kinds$), {}, "a blip is cached as no kind at all, never as a refusal")
	assert.deepEqual(clock.waits(), [2000], "the no-box cadence's first wait")

	clock.run()
	await settle()
	assert.deepEqual(
		get(kinds.kinds$).a,
		{ type: "image/jpeg", size: 9 },
		"the picture is a picture again",
	)
	assert.equal(asks, 2)
	kinds.want("a")
	await settle()
	assert.equal(asks, 2, "and an answer ends the asking")
})

test("the core's own 503 Offline is a wait, not a refusal", async () => {
	const clock = clockwork()
	const kinds = create_kinds(
		async () => {
			throw Object.assign(new Error("503 Offline"), { status: 503, statusText: "Offline" })
		},
		{ now: clock.now, later: clock.later },
	)
	kinds.want("a")
	await settle()
	assert.deepEqual(get(kinds.kinds$), {}, "no `{failed: true}`: the band waits for the shape")
	assert.deepEqual(clock.waits(), [2000])
})

test("a box that stays away waits longer each time, 2 s → 5 → 15 → 30, and never past it", async () => {
	const clock = clockwork()
	const kinds = create_kinds(
		async () => {
			throw new TypeError("Failed to fetch")
		},
		{ now: clock.now, later: clock.later },
	)
	kinds.want("a")
	await settle()
	const waits = [clock.waits().at(-1)]
	for (let i = 0; i < 4; i++) {
		clock.run()
		await settle()
		waits.push(clock.waits().at(-1))
	}
	assert.deepEqual(waits, [2000, 5000, 15000, 30000, 30000])
})

test("an answer ends a record's clock: a box that came back is asked at once", async () => {
	let n = 0
	const clock = clockwork()
	const kinds = create_kinds(
		async () => {
			n++
			if (n === 3) return { type: "image/png", size: 3 }
			throw new TypeError("Failed to fetch")
		},
		{ now: clock.now, later: clock.later },
	)
	kinds.want("a")
	await settle()
	clock.run()
	await settle()
	assert.deepEqual(clock.waits(), [5000], "the second miss climbs, as it should")
	clock.run() // the third ask, which the box answers
	await settle()
	assert.deepEqual(get(kinds.kinds$).a, { type: "image/png", size: 3 })
	assert.deepEqual(clock.waits(), [], "and the answer leaves nothing waiting")
})

test("'gone' and 'not yet' are told apart, whatever the door answered", () => {
	// The box's own word about the record: answered, and final.
	for (const status of [400, 403, 404, 410, 415, 422]) assert.equal(final({ status }), true)
	// "Nothing answered yet" — the phone's blip, the core's fabricated 503, a
	// service that is down, a door pacing us.
	assert.equal(final(new TypeError("Failed to fetch")), false, "a transport failure has no status")
	assert.equal(final({ status: 503, statusText: "Offline" }), false, "the core's own 503")
	assert.equal(final({ status: 500 }), false)
	assert.equal(final({ status: 502 }), false)
	assert.equal(final({ status: 429 }), false, "a pace, not a no")
	assert.equal(final({ status: 408 }), false)
	assert.equal(final(undefined), false)
})

test("two records are two asks, and one refusal doesn't shadow the other", async () => {
	const kinds = create_kinds(
		async (id) =>
			id === "gone"
				? Promise.reject(Object.assign(new Error("404"), { status: 404 }))
				: { type: "video/mp4", size: 99 },
		{ later: () => {} },
	)
	kinds.want("here")
	kinds.want("gone")
	await settle()
	assert.deepEqual(get(kinds.kinds$).here, { type: "video/mp4", size: 99 })
	assert.deepEqual(get(kinds.kinds$).gone, { failed: true })
})

test("the door is the record's own bytes, read as a HEAD", async () => {
	const seen = []
	const real = globalThis.fetch
	globalThis.fetch = async (url, opts) => {
		seen.push([url, opts?.method])
		return {
			ok: true,
			headers: new Map([
				["content-type", "image/gif; charset=binary"],
				["content-length", "4096"],
				["x-doc-pages", "12"],
				["x-media-width", "800"],
				["x-media-height", "480"],
			]),
		}
	}
	try {
		assert.deepEqual(await probe("hobab_dabab_kizuz_bogab"), {
			type: "image/gif",
			size: 4096,
			pages: 12,
			w: 800,
			h: 480,
		})
		assert.deepEqual(seen, [["/kurji/hobab_dabab_kizuz_bogab?raw=true", "HEAD"]])
	} finally {
		globalThis.fetch = real
	}
})

test("the shape a record's own answer carries is what a box is reserved from", () => {
	assert.deepEqual(dims_of({ type: "image/png", w: 800, h: 480 }), { w: 800, h: 480 })
	// Nothing measured, a refusal, junk, a half reading: no shape at all — the
	// fallback's turn (`lib/sizes.js`), never a guessed ratio.
	assert.equal(dims_of(undefined), null)
	assert.equal(dims_of({ failed: true, w: 800, h: 480 }), null)
	assert.equal(dims_of({ type: "image/png" }), null)
	assert.equal(dims_of({ type: "image/png", w: 800 }), null)
	assert.equal(dims_of({ type: "image/png", w: 0, h: 480 }), null)
	assert.equal(dims_of({ type: "image/png", w: NaN, h: 480 }), null)
})

test("a record the box won't serve is a refusal, whatever it said", async () => {
	const real = globalThis.fetch
	globalThis.fetch = async () => ({ ok: false, status: 404, headers: new Map() })
	try {
		await assert.rejects(
			() => probe("hobab_dabab_kizuz_bogab"),
			(e) => {
				assert.match(String(e), /404/, "the sentence every caller renders")
				assert.equal(e.status, 404, "and the fact that says 'gone' rather than 'not yet'")
				assert.equal(final(e), true)
				return true
			},
		)
	} finally {
		globalThis.fetch = real
	}
})

/** **The fabricated 503 carries the only two facts a `HEAD` can read**: there
 *  is no body, so `@utils/network`'s `core_offline` has `status` and
 *  `statusText` here — and both have to survive to `final`, or the core's "no
 *  box" becomes the box's "no such record" and the picture is a name. */
test("the core's 503 Offline reaches the cache as a wait, not as a missing file", async () => {
	const real = globalThis.fetch
	globalThis.fetch = async () => ({
		ok: false,
		status: 503,
		statusText: "Offline",
		headers: new Map(),
	})
	try {
		await assert.rejects(
			() => probe("hobab_dabab_kizuz_bogab"),
			(e) => {
				assert.equal(e.status, 503)
				assert.equal(e.statusText, "Offline")
				assert.equal(final(e), false, "nothing answered, so the record stays re-askable")
				return true
			},
		)
	} finally {
		globalThis.fetch = real
	}
})
