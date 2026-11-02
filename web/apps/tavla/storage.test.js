/**
 * The device's cache (`lib/storage.js`): one JSON blob under `tavla:cache`,
 * stamped with the shape that wrote it and bounded by bytes. The browser
 * things the module touches are `localStorage` — and `console.warn`, which is
 * where a write the store refused is said — so that is all this holds: no DOM,
 * no stores.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import {
	CACHE_BYTES,
	SHAPE,
	belongs_to,
	empty_cache,
	forget_cache,
	load_cache,
	save_cache,
	trim_cache,
} from "./lib/storage.js"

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

/** One transcript answer, as the box sends it (`slepau/tavla`'s
 *  `view.rs::Window`): the page's own messages, the message above it, and the
 *  edges saying where the read stands. `size` grows it for the byte cells. */
const read = (n, size = 1) => ({
	seq: n,
	head: null,
	pending: null,
	messages: [{ node: `n${n}`, role: "user", content: "x".repeat(size) }],
	before: null,
	has_before: true,
	has_after: false,
})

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

// ── what the cache holds: today's fields, and the reads ───────────────
test("a field beside today's fields is not part of the cache", () => {
	reset()
	localStorage.setItem("tavla:cache", JSON.stringify({ ...empty_cache(), local: { babab: "thought" } }))
	assert.deepEqual(load_cache(), empty_cache())
})

test("the read this build writes round-trips, bytes for bytes", () => {
	reset()
	const cache = {
		...empty_cache(),
		conversations: [{ id: "babab" }],
		// The stamp is the owner's *name*: the settings view that used to sit
		// here could not say whose blob it was (bug 2026-09-28). `at` is the
		// device's own recency, and the rest is the read as it arrived.
		transcripts: { babab: { at: 7, ...read(1) } },
		user: "rubend",
		current_id: "babab",
	}
	save_cache(cache)
	assert.deepEqual(load_cache(), cache)
	// What the log boots on is the read itself: the messages, in the box's
	// order, with its own seams beside them.
	const seed = load_cache().transcripts.babab
	assert.deepEqual(seed.messages, cache.transcripts.babab.messages)
	assert.equal(seed.has_before, true)
	assert.equal(seed.has_after, false)
})

test("a blob of another shape is not read", () => {
	reset()
	// A blob written before the shape was stamped, holding a view the build of
	// the day called the conversation: not this cache's, so a miss.
	localStorage.setItem(
		"tavla:cache",
		JSON.stringify({
			conversations: [{ id: "babab" }],
			transcripts: { babab: { seq: 1, messages: [] } },
			user: "rubend",
			current_id: "babab",
		}),
	)
	assert.deepEqual(load_cache(), empty_cache())
	// A shape from after this one is no more readable than one from before.
	localStorage.setItem("tavla:cache", JSON.stringify({ ...empty_cache(), v: SHAPE + 1 }))
	assert.deepEqual(load_cache(), empty_cache())
	// Stamped as this shape, but holding an entry that is not a read: dropped,
	// never handed on to be drawn.
	localStorage.setItem(
		"tavla:cache",
		JSON.stringify({ ...empty_cache(), transcripts: { babab: { babab: "thought" }, oops: 7 } }),
	)
	assert.deepEqual(load_cache(), empty_cache())
})

// ── whose blob is it ──────────────────────────────────────────────────
test("another person's blob is never read", () => {
	reset()
	save_cache({ ...empty_cache(), transcripts: { babab: { at: 1, ...read(1) } }, user: "milo", current_id: "babab" })
	const blob = load_cache()
	assert.equal(blob.user, "milo") // the stamp rides the new shape untouched
	assert.equal(belongs_to(blob, "rubend"), false)
	assert.equal(belongs_to(blob, "milo"), true)
})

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
	save_cache({
		...empty_cache(),
		conversations: [{ id: "babab" }],
		transcripts: { babab: { at: 1, ...read(1) } },
		user: "rubend",
		current_id: "babab",
	})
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
		v: SHAPE,
		conversations: [],
		transcripts: {},
		owed: {},
		user: null,
		current_id: null,
	})
})

// ── the byte budget ───────────────────────────────────────────────────
test("under the budget nothing is evicted; over it, whole conversations go, oldest use first", () => {
	reset()
	const size = 200
	const cache = {
		...empty_cache(),
		conversations: ["old", "mid", "new", "open"].map((id) => ({ id })),
		// `open` is the least recently used *and* the chat the boot draws: the
		// blob's `current_id` outranks the recency order.
		transcripts: {
			old: { at: 1, ...read(1, size) },
			mid: { at: 2, ...read(2, size) },
			new: { at: 3, ...read(3, size) },
			open: { at: 0, ...read(4, size) },
		},
		current_id: "open",
	}
	// A small blob is untouched by the default budget: the cap is a cap, not a
	// policy to shrink what already fits.
	assert.deepEqual(trim_cache(cache), cache)

	// ASCII throughout, so a blob's string length is its byte count — the
	// measure `CACHE_BYTES` is stated in. This budget holds the open read and
	// the newest one, and nothing else.
	const budget = JSON.stringify({
		...cache,
		transcripts: { open: cache.transcripts.open, new: cache.transcripts.new },
	}).length
	assert.ok(budget < CACHE_BYTES)
	const kept = trim_cache(cache, budget)
	assert.deepEqual(Object.keys(kept.transcripts).sort(), ["new", "open"])
	// Whole, never a slice: the evicted one is gone, and the kept one still
	// holds every message its read carried.
	assert.deepEqual(kept.transcripts.new.messages, cache.transcripts.new.messages)
	assert.deepEqual(kept.transcripts.old, undefined)
	assert.ok(JSON.stringify(kept).length <= budget)

	// A budget under the blob's own fixed cost takes the oldest rows with it —
	// and still never the open conversation's.
	const squeezed = trim_cache(cache, 10)
	assert.deepEqual(Object.keys(squeezed.transcripts), ["open"])
	assert.deepEqual(squeezed.conversations.map((c) => c.id), ["open"])
	assert.deepEqual(squeezed.transcripts.open.messages, cache.transcripts.open.messages)
})

// ── a write that fails is said ────────────────────────────────────────
test("a store that refuses the write is said, and the app goes on without it", () => {
	reset()
	const said = []
	const warn = console.warn
	const set = localStorage.setItem
	console.warn = (...args) => void said.push(args)
	localStorage.setItem = () => {
		const e = new Error("The quota has been exceeded.")
		e.name = "QuotaExceededError"
		throw e
	}
	try {
		save_cache({ ...empty_cache(), user: "rubend", current_id: "babab" })
	} finally {
		localStorage.setItem = set
		console.warn = warn
	}
	// One line, and it names the reason: silence is the one answer a refused
	// write may not give.
	assert.equal(said.length, 1)
	assert.match(said[0][0], /couldn't save the cache/)
	assert.equal(said[0][1]?.name, "QuotaExceededError")
	// Nothing else broke: the throw wrote nothing, and the next write lands.
	assert.equal(localStorage.getItem("tavla:cache"), null)
	save_cache({
		...empty_cache(),
		transcripts: { babab: { at: 1, ...read(1) } },
		user: "rubend",
		current_id: "babab",
	})
	assert.equal(belongs_to(load_cache(), "rubend"), true)
})

// ── a device with no storage ──────────────────────────────────────────
test("a device with no storage at all still boots", () => {
	reset()
	const warn = console.warn
	console.warn = () => {}
	// No `localStorage` at all.
	const held = globalThis.localStorage
	delete globalThis.localStorage
	try {
		assert.deepEqual(load_cache(), empty_cache())
		save_cache({ ...empty_cache(), user: "rubend" })
		forget_cache()
	} finally {
		globalThis.localStorage = held
	}
	// And the one a browser refuses by throwing (a private window, storage
	// denied): the same road, from every door.
	globalThis.localStorage = {
		getItem: () => {
			throw new Error("storage denied")
		},
		setItem: () => {
			throw new Error("storage denied")
		},
		removeItem: () => {
			throw new Error("storage denied")
		},
	}
	try {
		assert.deepEqual(load_cache(), empty_cache())
		save_cache({ ...empty_cache(), user: "rubend" })
		forget_cache()
	} finally {
		globalThis.localStorage = held
		console.warn = warn
	}
})

// ── the outbox rides the blob ─────────────────────────────────────────
// `owed$` is a message the transport dropped (`lib/sync.js`), and a message is
// a person's words: a reload with no box must not lose what was typed. The
// queue is written beside the conversations under the same person stamp, and
// it is never evicted for bytes — a queued write outranks cached history.
const owed_entry = (over = {}) => ({
	client_id: "d-1",
	text: "are you there?",
	attachments: [],
	door: "turn",
	body: { conversation: "c", messages: [{ role: "user", content: "are you there?" }], detach: true, client_id: "d-1" },
	state: "queued",
	seq: null,
	...over,
})

test("a queued message survives the blob — same id, same words, same body", () => {
	reset()
	const entry = owed_entry()
	save_cache({ ...empty_cache(), user: "rubend", owed: { c: [entry] } })
	assert.deepEqual(load_cache().owed, { c: [entry] })
})

test("a half-entry is not read back as a message", () => {
	reset()
	localStorage.setItem(
		"tavla:cache",
		JSON.stringify({
			...empty_cache(),
			user: "rubend",
			owed: {
				c: [owed_entry(), { client_id: "d-2" }, { text: "no id" }, null],
				empty: [],
			},
		}),
	)
	// Only what this build could send: a broken entry would send a broken
	// message, and a cache miss is honest where that is not.
	assert.deepEqual(load_cache().owed, { c: [owed_entry()] })
})

test("a queued message is not evicted for bytes", () => {
	const entry = owed_entry()
	const cache = {
		...empty_cache(),
		user: "rubend",
		conversations: [{ id: "c" }],
		transcripts: { c: { at: 1, ...read(1, 5000) } },
		owed: { c: [entry] },
	}
	const squeezed = trim_cache(cache, 200)
	assert.deepEqual(squeezed.owed, { c: [entry] }, "a write is never cache")
})
