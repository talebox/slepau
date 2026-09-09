import { test } from "node:test"
import assert from "node:assert/strict"
import {
	ask_sets,
	cached,
	fold_facts_page,
	fold_marks,
	fold_places_page,
	invalidate,
	need_sets,
	prime,
} from "./snapshot.js"
import { empty_membership, filter_key, make_filter } from "./views.js"

// The folds are the testable half of the doors (`albums.js`'s precedent:
// pure shapes under `node --test`, the fetch shells stay thin) — nothing
// in this file touches the network.

const empty = () => ({
	facts: new Map(),
	marks: new Map(),
	colours: new Map(),
	places: null,
	sets: new Map(),
})
const M = (over) => ({ ...empty_membership(), ...over })
const Q = (over = {}) => ({ membership: empty_membership(), q: "", clock: "taken", ...over })

// ── the facts pages ────────────────────────────────────────────────────────

test("a facts page folds in keyed by id, in the door's own order", () => {
	const before = empty()
	const one = fold_facts_page(before, [
		{ id: "babab", name: "a.jpg", kind: "image", created: 1 },
		{ id: "dabab", name: "b.jpg", kind: "image", created: 2 },
	])
	const two = fold_facts_page(one, [{ id: "fabab", name: "c.mp4", kind: "video", created: 3 }])
	assert.deepEqual([...two.facts.keys()], ["babab", "dabab", "fabab"])
	assert.equal(two.facts.get("dabab").name, "b.jpg")
	assert.equal(before.facts.size, 0, "the caller's snap is untouched")
	assert.notEqual(two, one, "a page is a new snap — reactivity keys off identity")
	assert.equal(two.places, null, "places stay unanswered until their own door")
})

test("marks fold word-major, keyed kind:word, told a plain flag", () => {
	const snap = fold_marks(empty(), {
		words: [
			{ word: "dog", kind: "label", marks: [["babab", 1, true], ["dabab", 0.66]] },
			{ word: "anna", kind: "person", marks: [["babab", 1, true]] },
		],
		colours: [["babab", "k7", 0.82]],
	})
	const dog = snap.marks.get("label:dog")
	assert.deepEqual([dog.kind, dog.word], ["label", "dog"])
	assert.deepEqual(dog.marks.get("babab"), { s: 1, told: true })
	assert.deepEqual(dog.marks.get("dabab"), { s: 0.66, told: false })
	assert.ok(snap.marks.has("person:anna"))
	assert.deepEqual(snap.colours.get("babab"), { anchor: "k7", purity: 0.82 })
})

test("a marks body that never came leaves the vocabulary empty, never broken", () => {
	const snap = fold_marks(empty(), null)
	assert.equal(snap.marks.size, 0)
	assert.equal(snap.colours.size, 0)
})

test("the first places page turns null into a Map; later pages fold in", () => {
	const one = fold_places_page(empty(), [
		{ id: "babab", paths: ["hosts/anna/Pictures"], mtime: 11 },
	])
	assert.deepEqual(one.places.get("babab"), { paths: ["hosts/anna/Pictures"], mtime: 11 })
	const two = fold_places_page(one, [{ id: "dabab", paths: ["hosts/bob/videos"] }])
	assert.equal(two.places.size, 2)
	assert.equal(two.places.get("dabab").mtime, undefined, "mtime is optional on the wire")
	assert.equal(one.places.size, 1, "immutable-ish: the earlier snap keeps its page")
})

// ── what wants a /lanli/members ask ───────────────────────────────────────

test("need_sets asks for chosen semantic text and near, and nothing local", () => {
	const membership = M({
		all_of: [
			make_filter("kind", "image"),
			make_filter("label", "dog"),
			make_filter("text", "sunset"),
		],
		none_of: [{ type: "near", value: { seed: { type: "word", value: "dog" } } }],
	})
	const asks = need_sets(empty(), Q({ membership }))
	assert.deepEqual(
		asks.map((f) => f.type),
		["text", "near"],
		"kind is local, label is in the marks — neither settles",
	)
})

test("the live tail wants a set too, once, and not when it just repeats a pill", () => {
	const asks = need_sets(empty(), Q({ q: " beach " }))
	assert.deepEqual(asks, [{ type: "text", value: "beach" }], "trimmed, a real filter")
	const membership = M({ all_of: [make_filter("text", "beach")] })
	assert.equal(
		need_sets(empty(), Q({ membership, q: "beach" })).length,
		1,
		"the pill and the tail share one key — one ask",
	)
})

test("a landed or in-flight set is not asked again", () => {
	const membership = M({ all_of: [make_filter("text", "sunset")] })
	const landed = {
		...empty(),
		sets: new Map([[filter_key(make_filter("text", "sunset")), new Map()]]),
	}
	assert.deepEqual(need_sets(landed, Q({ membership })), [])
	const in_flight = {
		...empty(),
		sets: new Map([[filter_key(make_filter("text", "sunset")), null]]),
	}
	assert.deepEqual(need_sets(in_flight, Q({ membership })), [], "null means asked, settling")
})

// ── the module cache ──────────────────────────────────────────────────────

test("prime holds a snap by identity; invalidate drops it for the next pull", () => {
	invalidate()
	assert.equal(cached(), null)
	const snap = empty()
	assert.equal(prime(snap), snap)
	assert.equal(cached(), snap, "the very object, not a copy — identity is the cache key")
	invalidate()
	assert.equal(cached(), null)
})

test("ask_sets with nothing to ask answers the same snap, no wire touched", async () => {
	const snap = empty()
	assert.equal(await ask_sets(snap, []), snap)
	assert.equal(await ask_sets(snap, undefined), snap)
})
