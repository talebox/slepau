/**
 * The device's cache (`lib/storage.js`): one JSON blob under `tavla:cache`.
 * The only browser thing the module touches is `localStorage`, so that is
 * all this holds — no DOM, no stores.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { load_cache, save_cache, empty_cache, belongs_to, forget_cache } from "./lib/storage.js"

const store = new Map()
globalThis.localStorage = {
	getItem: (k) => (store.has(k) ? store.get(k) : null),
	setItem: (k, v) => void store.set(k, String(v)),
	removeItem: (k) => void store.delete(k),
	clear: () => store.clear(),
}

const reset = () => {
	store.clear()
}

// ── the keys from before the box owned the conversations ──────────────
// They are not this cache's: nothing reads them, nothing clears them.
test("the old localStorage keys are left exactly where they are", () => {
	reset()
	localStorage.setItem("tavla:conversations", '[{"id":"babab"}]')
	localStorage.setItem("tavla:settings", '{"effort":"high"}')
	load_cache()
	assert.equal(localStorage.getItem("tavla:conversations"), '[{"id":"babab"}]')
	assert.equal(localStorage.getItem("tavla:settings"), '{"effort":"high"}')
})

// ── what the cache holds: today's four fields ─────────────────────────
test("a field beside today's four is not part of the cache", () => {
	reset()
	localStorage.setItem("tavla:cache", JSON.stringify({ ...empty_cache(), local: { babab: "thought" } }))
	assert.deepEqual(load_cache(), empty_cache())
})

test("a cache round-trips the shape this build writes", () => {
	reset()
	const cache = {
		conversations: [{ id: "babab" }],
		transcripts: { babab: { seq: 1, messages: [], pending: null } },
		// The stamp is the owner's *name*: the settings view that used to sit
		// here could not say whose blob it was (bug 2026-09-28).
		user: "rubend",
		current_id: "babab",
	}
	save_cache(cache)
	assert.deepEqual(load_cache(), cache)
})

// ── whose blob is it ──────────────────────────────────────────────────
test("a stamped cache belongs to the person its stamp names, and to no one else", () => {
	reset()
	const cache = { ...empty_cache(), user: "rubend" }
	assert.equal(belongs_to(cache, "rubend"), true)
	assert.equal(belongs_to(cache, "milo"), false)
})

test("an unstamped cache belongs to nobody", () => {
	reset()
	assert.equal(belongs_to(empty_cache(), "rubend"), false)
	assert.equal(belongs_to({ ...empty_cache(), user: "rubend" }, ""), false)
	assert.equal(belongs_to({ ...empty_cache(), user: "rubend" }, null), false)
	// The old shape: the user view sat under `user`, and a view cannot claim
	// a name — so it is read as no stamp at all.
	assert.equal(belongs_to({ ...empty_cache(), user: { effort: "high" } }, "rubend"), false)
})

test("forget_cache takes the blob and leaves every other key", () => {
	reset()
	save_cache({ conversations: [{ id: "babab" }], transcripts: {}, user: "rubend", current_id: "babab" })
	localStorage.setItem("period", "3600")
	forget_cache()
	assert.equal(localStorage.getItem("tavla:cache"), null)
	assert.equal(localStorage.getItem("period"), "3600")
	assert.deepEqual(load_cache(), empty_cache())
})

test("nothing at all reads as the empty cache", () => {
	reset()
	assert.deepEqual(load_cache(), empty_cache())
	assert.deepEqual(load_cache(), {
		conversations: [],
		transcripts: {},
		user: null,
		current_id: null,
	})
})
