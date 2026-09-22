import test from "node:test"
import assert from "node:assert"
import {
	Bucket,
	REFUSED_FLOOR_MS,
	held,
	is_refusal,
	may_poll,
	paced,
	wait_ms_of,
} from "./lanli.js"

/** The shape `fetchE` rejects with: the sentence, plus status and headers */
const refusal = (status, headers = {}) =>
	Object.assign(new String(`${status} slow down`), { status, headers: new Headers(headers) })

const rejects = (p, want) =>
	assert.rejects(p, (e) => {
		want(e)
		return true
	})

test("a refusal is the door's own 'not now' — a 429, or a named wait", () => {
	assert.equal(is_refusal(refusal(429)), true)
	assert.equal(is_refusal(refusal(503, { "retry-after": "3" })), true)
	// A door that never answered is silence, not a refusal: lanli is
	// optional, and a missing one must not grow a line about itself
	assert.equal(is_refusal("Couldn't reach /lanli/about: fetch failed"), false)
	assert.equal(is_refusal(new Error("nope")), false)
	assert.equal(is_refusal(undefined), false)
})

test("the wait is the server's own number, in its own units", () => {
	assert.equal(wait_ms_of(refusal(429, { "retry-after": "5" })), 5000)
	// tower_governor sends both spellings; `x-ratelimit-after` is the other
	assert.equal(wait_ms_of(refusal(429, { "x-ratelimit-after": "2" })), 2000)
	assert.equal(
		wait_ms_of(refusal(429, { "retry-after": "7", "x-ratelimit-after": "2" })),
		7000
	)
	// A 429 with no number still means not now
	assert.equal(wait_ms_of(refusal(429)), REFUSED_FLOOR_MS)
	// …and the client's own hold carries its number the same way
	assert.equal(wait_ms_of(held(2500)), 2500)
})

test("the bucket holds every ask until the wait is out", () => {
	let t = 1000
	const b = new Bucket(() => t)
	assert.equal(b.open(), true)
	assert.equal(b.hold(refusal(429, { "retry-after": "5" })), 5000)
	assert.equal(b.open(), false)
	t += 4999
	assert.equal(b.wait_ms(), 1)
	assert.equal(b.open(), false)
	t += 1
	assert.equal(b.open(), true)
	// The longest hold wins: a shorter wait named later cannot reopen it early
	b.hold(9000)
	b.hold(refusal(429, { "retry-after": "1" }))
	assert.equal(b.wait_ms(), 9000)
})

test("a paced door refuses on the spot while held, and holds on a real refusal", async () => {
	let t = 0
	const b = new Bucket(() => t)
	const asked = []
	const door = paced(b, (q) => {
		asked.push(q)
		return Promise.reject(refusal(429, { "retry-after": "3" }))
	})
	await rejects(door("a"), (e) => {
		assert.equal(is_refusal(e), true)
		assert.equal(wait_ms_of(e), 3000)
	})
	assert.deepEqual(asked, ["a"])
	// Held: the ask never leaves the client, and the refusal it makes
	// itself has the same shape as the door's own
	await rejects(door("b"), (e) => assert.equal(wait_ms_of(e), 3000))
	assert.deepEqual(asked, ["a"])
	// The hint is up: the door is asked again
	t += 3000
	await rejects(door("c"), (e) => assert.equal(wait_ms_of(e), 3000))
	assert.deepEqual(asked, ["a", "c"])
})

test("a door that answers is asked; one that is simply gone is not a hold", async () => {
	let t = 0
	const b = new Bucket(() => t)
	const answered = []
	const door = paced(b, (q) => {
		answered.push(q)
		return Promise.resolve(`answer ${q}`)
	})
	assert.equal(await door("x"), "answer x")
	assert.equal(b.open(), true)

	const quiet = paced(b, () => Promise.reject("Couldn't reach /lanli/stats: gone"))
	await rejects(quiet("y"), (e) => assert.equal(String(e), "Couldn't reach /lanli/stats: gone"))
	assert.equal(b.open(), true)
	assert.deepEqual(answered, ["x"])
})

test("the busy line's poll yields to the lightbox and to a refusal", () => {
	let t = 0
	const b = new Bucket(() => t)
	assert.equal(may_poll(b, false), true)
	// A walk is up: browsing has the bucket
	assert.equal(may_poll(b, true), false)
	// The door is refusing: the poll waits out the server's own number
	b.hold(5000)
	assert.equal(may_poll(b, false), false)
	t += 4999
	assert.equal(may_poll(b, false), false)
	t += 1
	assert.equal(may_poll(b, false), true)
})
