/**
 * The overlay's tavla source, held pure (`lib/rows.js`): the box's
 * `{id, title, snippet, at}` rows become the overlay's `{id, title, where}`,
 * and nothing is invented where the box said nothing.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { rows_from } from "./lib/rows.js"

test("a box row is a row: id, title, and the snippet as the where", () => {
	assert.deepEqual(
		rows_from([
			{ id: "babab_dabab", title: "the lake photo", snippet: "…the lake photo please…", at: 7 },
		]),
		[{ id: "babab_dabab", title: "the lake photo", where: "…the lake photo please…" }],
	)
})

test("a title-only hit carries no where — the title is the where", () => {
	assert.deepEqual(rows_from([{ id: "babab_dabab", title: "Groceries", snippet: "", at: 0 }]), [
		{ id: "babab_dabab", title: "Groceries", where: "" },
	])
})

test("a source that answered something that is not a list answers nothing", () => {
	assert.deepEqual(rows_from(undefined), [])
	assert.deepEqual(rows_from({ error: "nope" }), [])
	assert.deepEqual(rows_from([]), [])
})
