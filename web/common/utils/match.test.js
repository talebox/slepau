/**
 * The household's matching rule, held without a server (`match.js`): the
 * words a query cuts into, and when a field holds them. The same rule is
 * `common/src/search.rs`'s, and the librarian's before it
 * (`slepau/lanli/src/search.rs::tokens`/`hits`).
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { words, holds } from "./match.js"

test("a query is lowercased words, deduped, in order", () => {
	assert.deepEqual(words("  Stale   Wrong "), ["stale", "wrong"])
	assert.deepEqual(words("lake lake photo"), ["lake", "photo"], "a repeat is one word")
	assert.deepEqual(words("2025-05-30T11:44:04"), ["2025", "05", "30t11", "44", "04"])
	assert.deepEqual(words("(trip)"), ["trip"], "punctuation is a cut, never a choke")
	assert.deepEqual(words("café"), ["café"])
	assert.deepEqual(words(""), [])
	assert.deepEqual(words("   "), [])
	assert.deepEqual(words("((("), [], "nothing but punctuation is no words at all")
	assert.deepEqual(words(null), [])
	assert.deepEqual(words(undefined), [])
})

test("every word must land, each as the start of a word of the field", () => {
	assert.ok(holds("A paddle boat floats on a lake.", "paddle"))
	assert.ok(holds("A paddle boat floats on a lake.", "paddle lake"), "words need not be adjacent")
	assert.ok(holds("lake_house.jpg", "lake"), "lake finds lake_house.jpg")
	assert.ok(holds("the lakes", "lake"), "and lakes")
	assert.ok(!holds("lake_house.jpg", "ake"), "a mid-word fragment finds nothing")
	assert.ok(!holds("A paddle boat", "paddle zebra"), "one word missing and the field does not hold")
	assert.ok(!holds("", "lake"))
	assert.ok(!holds("lake", ""), "nothing asked holds nothing")
	assert.ok(!holds("lake", "   "))
})

test("case folds, and a word need not be in the field's first word", () => {
	assert.ok(holds("Stale Bread", "stale"))
	assert.ok(holds("Stale Bread", "STALE"))
	assert.ok(holds("a very stale loaf", "stale"))
	assert.ok(holds("un café très fort", "CAFÉ"), "case folds")
	assert.ok(!holds("un cafe tres fort", "café"), "an accent is kept exact, never folded away")
})
