import test from "node:test"
import assert from "node:assert"
import {
	freshness,
	FRESH_DAYS,
	FRESH_HOUR_S,
	FRESH_SPAN_S,
} from "./freshness.js"

/** A fixed clock: the decay is pure, so the test needs no tolerance. */
const NOW_MS = Date.UTC(2026, 8, 25, 12, 0, 0)
const NOW_S = NOW_MS / 1000
/** The freshness of a write `s` seconds old. */
const ago = (s) => freshness(NOW_S - s, NOW_MS)

test("a write within the hour is fresh — the top rung is flat", () => {
	assert.equal(FRESH_DAYS, 30)
	assert.equal(FRESH_HOUR_S, 3600)
	assert.equal(ago(0), 1)
	assert.equal(ago(1), 1)
	assert.equal(ago(60), 1)
	assert.equal(ago(FRESH_HOUR_S), 1, "the flat rung includes its own edge")
	// The default clock needs no injection in the component
	assert.equal(freshness(Date.now() / 1000 - 10), 1)
	// Seconds arrive over JSON as numbers, but a numeric string is the same
	assert.equal(freshness(String(NOW_S - 60), NOW_MS), 1)
})

test("past the hour it fades linearly, one day still nearly whole", () => {
	// The decay's own midpoint is exactly a half
	assert.equal(ago(FRESH_HOUR_S + (FRESH_SPAN_S - FRESH_HOUR_S) / 2), 0.5)
	// A day old: faded, but nowhere near gone
	assert.ok(ago(24 * 3600) > 0.9 && ago(24 * 3600) < 1)
	// A week: a little over three quarters
	assert.ok(ago(7 * 86400) > 0.76 && ago(7 * 86400) < 0.78)
	// Crossing the hour is a slope, never a cliff
	assert.ok(ago(FRESH_HOUR_S + 1) < 1)
	assert.ok(ago(FRESH_HOUR_S + 1) > 0.999)
})

test("older is never fresher — monotone, and always inside 0..1", () => {
	const ages = [
		0,
		1,
		60,
		FRESH_HOUR_S - 1,
		FRESH_HOUR_S,
		FRESH_HOUR_S + 1,
		2 * FRESH_HOUR_S,
		86400,
		7 * 86400,
		14 * 86400,
		29 * 86400,
		30 * 86400,
		31 * 86400,
		365 * 86400,
	]
	let prev = Infinity
	for (const age of ages) {
		const f = ago(age)
		assert.ok(Number.isFinite(f), `age ${age}s: ${f}`)
		assert.ok(f >= 0 && f <= 1, `age ${age}s is outside 0..1: ${f}`)
		assert.ok(f <= prev, `age ${age}s is fresher than a younger write: ${f} > ${prev}`)
		prev = f
	}
})

test("at thirty days the edge is gone, and stays gone", () => {
	assert.ok(ago(FRESH_SPAN_S - 1) > 0, "the last moment still holds a trace")
	assert.equal(ago(FRESH_SPAN_S), 0)
	assert.equal(ago(FRESH_SPAN_S + 1), 0)
	assert.equal(ago(365 * 86400), 0)
	assert.equal(freshness(NOW_S - 400 * 86400, NOW_MS), 0)
})

test("no age is no claim: missing, zero or nonsense modified is 0", () => {
	for (const bad of [undefined, null, 0, "0", "", "nonsense", NaN, -5, Infinity]) {
		assert.equal(freshness(bad, NOW_MS), 0, `modified=${String(bad)}`)
	}
	// A write from the future is simply fresh, never negative or > 1
	assert.equal(ago(-60), 1)
	// A clock that is not a number claims nothing either
	assert.equal(freshness(NOW_S, NaN), 0)
})
