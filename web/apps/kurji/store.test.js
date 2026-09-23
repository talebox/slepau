/**
 * `store.js`'s one pure sentence: the delete toast's progress line.
 * `store.js` itself reaches for `@utils/network`, the `.ts` stores and
 * Svelte at the top, so plain `node --test` cannot import it — the
 * sentence lives in `remove_line.js` (the split `uploads.js` gave
 * `uploaded_line`), and the call site below is held to it by the store's
 * own source.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { removed_line } from "./remove_line.js"

const STORE = readFileSync(new URL("./store.js", import.meta.url), "utf8")

test("the delete toast's total is the batch's own count, never a shrinking sum", () => {
	// The first progress event of a three-file batch: the file in flight
	// is in neither `done` nor `left`, so `done + left + failed` reads 2
	// while the batch is still 3.
	assert.equal(removed_line(0, 3), "Removed 0 of 3.")
	assert.equal(removed_line(1, 3), "Removed 1 of 3.")
	assert.equal(removed_line(3, 3), "Removed 3 of 3.")
})

test("a failure rides its own clause, never a recomputed denominator", () => {
	assert.equal(removed_line(1, 3, 1), "Removed 1 of 3. 1 failed.")
	assert.equal(removed_line(2, 3, 2), "Removed 2 of 3. 2 failed.")
	// No failure, no clause — the plain line, exactly as it always read.
	assert.equal(removed_line(2, 3, 0), "Removed 2 of 3.")
})

test("remove_many wears the batch's own length, and keeps its goodbye", () => {
	assert.match(STORE, /removed_line\(done, v_array\.length, failed\)/)
	assert.doesNotMatch(STORE, /done \+ left \+ failed/)
	// The final notification's wording is untouched: a whole batch says
	// the success line, a partial one names the failures.
	assert.match(STORE, /Removed \$\{results\.length\} item\(s\), \$\{failed\.length\} failed\./)
	assert.match(STORE, /Removed \$\{results\.length\} items successfully!/)
})
