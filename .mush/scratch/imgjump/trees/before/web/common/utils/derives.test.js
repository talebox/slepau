import test from "node:test"
import assert from "node:assert/strict"

import { DERIVE_BUDGET_MS, DERIVE_PROBES, ask_derive, retry_wait_ms } from "./derives.js"

/** The door's own answers, one after another (`202` repeats when the queue
 *  runs out), and the hrefs the ask fetched. */
const door = (answers) => {
	const seen = []
	const fetch_impl = async (href) => {
		const a = answers.shift() ?? { status: 202, retry: "2" }
		seen.push(href)
		return {
			status: a.status,
			ok: a.status >= 200 && a.status < 300,
			headers: { get: (h) => (h.toLowerCase() === "retry-after" ? (a.retry ?? null) : null) },
			blob: async () => a.body ?? {},
		}
	}
	return { fetch_impl, seen }
}

// The defect a cold derive leaves: an `<img>` cannot read a status, so
// "building, come back" and "no such derive" arrive as the same `error` —
// and baking the first as the second freezes a caller for the page session.
// These cells pin the ask's decisions.

test("a building derive is asked again, and it paints when the bytes land", async () => {
	const { fetch_impl, seen } = door([
		{ status: 202, retry: "2" },
		{ status: 200, body: "the bytes" },
	])
	const waits = []
	const states = []
	const said = await ask_derive("/kurji/abc?type=image/webp&max=500_2", {
		fetch: fetch_impl,
		sleep: (ms) => (waits.push(ms), Promise.resolve()),
		on_state: (s) => states.push(s),
	})
	assert.equal(said.said, "ready")
	assert.equal(said.blob, "the bytes", "the ask brings the bytes, so the element need not ask twice")
	assert.deepEqual(waits, [2000], "the door's own Retry-After, honoured as said — no earlier")
	assert.deepEqual(states, ["building"], "the wait is visible to the caller")
	assert.equal(seen.length, 2)
})

test("a 204 or a 404 is 'no picture', a failed ask is 'failed' — and it never probes twice", async () => {
	const missing = door([{ status: 204 }])
	assert.equal(
		(await ask_derive("x", { fetch: missing.fetch_impl, sleep: async () => {} })).said,
		"no-picture",
		"a real 204 is final: there is no such derive"
	)
	assert.equal(missing.seen.length, 1, "no second ask for a derive that does not exist")

	const gone = door([{ status: 404 }])
	assert.equal(
		(await ask_derive("x", { fetch: gone.fetch_impl, sleep: async () => {} })).said,
		"no-picture"
	)
	assert.equal(gone.seen.length, 1)

	let asked = 0
	const offline = await ask_derive("x", {
		fetch: async () => (asked++, Promise.reject(new Error("offline"))),
		sleep: async () => {},
	})
	assert.equal(offline.said, "failed", "a rejected ask reached no door")
	assert.equal(asked, 1)
})

test("a build that never lands is bounded in asks and in clock", async () => {
	// The ask cap: the door's own 1 s beat runs into `DERIVE_PROBES` first.
	let clock = 0
	const fast = door(Array.from({ length: 500 }, () => ({ status: 202, retry: "1" })))
	const a = await ask_derive("x", {
		fetch: fast.fetch_impl,
		sleep: (ms) => ((clock += ms), Promise.resolve()),
		now: () => clock,
	})
	assert.equal(a.said, "no-picture", "a build that never lands settles on today's behaviour")
	assert.ok(fast.seen.length <= DERIVE_PROBES, `asks: ${fast.seen.length}`)
	assert.ok(clock <= DERIVE_BUDGET_MS, `clock: ${clock}`)

	// The clock cap: a door asking for a long wait stops before the ask cap.
	let slow_clock = 0
	const slow = door(Array.from({ length: 500 }, () => ({ status: 202, retry: "20" })))
	const b = await ask_derive("x", {
		fetch: slow.fetch_impl,
		sleep: (ms) => ((slow_clock += ms), Promise.resolve()),
		now: () => slow_clock,
	})
	assert.equal(b.said, "no-picture")
	assert.ok(slow.seen.length < DERIVE_PROBES, `asks: ${slow.seen.length}`)
	assert.ok(slow_clock <= DERIVE_BUDGET_MS, `clock: ${slow_clock}`)
})

test("a caller that left stops the asking before the next probe", async () => {
	let asked = 0
	const { fetch_impl } = door([{ status: 202, retry: "2" }, { status: 200, body: {} }])
	const said = await ask_derive("x", {
		stop: () => asked >= 1,
		fetch: async (href) => (asked++, fetch_impl(href)),
		sleep: async () => {},
	})
	assert.equal(said.said, "stopped", "a caller that left made no claim about the derive")
	assert.equal(asked, 1, "no second ask for a caller nobody can paint for")
})

test("the retry wait is the door's own answer, clamped and never a sleeper", () => {
	// The door's `Retry-After` is the wait — asked again when it says to, not
	// our own backoff grown off it.
	assert.equal(retry_wait_ms("2"), 2000)
	assert.equal(retry_wait_ms("7.5"), 7500)
	// No Retry-After (or a nonsense one) still gets the door's own beat
	assert.equal(retry_wait_ms(null), 2000)
	assert.equal(retry_wait_ms("soon"), 2000)
	// Never quicker than a second, never longer than twenty
	assert.equal(retry_wait_ms("0.2"), 1000)
	assert.equal(retry_wait_ms("600"), 20_000)
})
