/**
 * The overlay's tavla source, held pure (`lib/rows.js`): the box's
 * `{id, title, snippet, at}` rows become the overlay's
 * `{id, title, where, when}`, and nothing is invented where the box said
 * nothing.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { rows_from } from "./lib/rows.js"
import { stamp } from "./lib/time.js"

// A stamp the rule owns, not a clock this test would have to pin: the box's
// `at` is Unix seconds and `lib/time.js::stamp` is the one date a row shows.
const AT = 1_760_000_000

test("a box row is a row: id, title, the snippet as the where, and its stamp", () => {
	assert.deepEqual(
		rows_from([
			{ id: "babab_dabab", title: "the lake photo", snippet: "…the lake photo please…", at: AT },
		]),
		[
			{
				id: "babab_dabab",
				title: "the lake photo",
				where: "…the lake photo please…",
				when: stamp(AT),
			},
		],
	)
})

test("a title-only hit carries no where — the title is the where", () => {
	assert.deepEqual(rows_from([{ id: "babab_dabab", title: "Groceries", snippet: "", at: AT }]), [
		{ id: "babab_dabab", title: "Groceries", where: "", when: stamp(AT) },
	])
})

test("a hit with no instant draws no stamp at all", () => {
	assert.deepEqual(rows_from([{ id: "babab_dabab", title: "Groceries", at: 0 }]), [
		{ id: "babab_dabab", title: "Groceries", where: undefined, when: "" },
	])
})

test("a source that answered something that is not a list answers nothing", () => {
	assert.deepEqual(rows_from(undefined), [])
	assert.deepEqual(rows_from({ error: "nope" }), [])
	assert.deepEqual(rows_from([]), [])
})
