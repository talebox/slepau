/**
 * **A cached search says it is cached, and gives the row the words it has.**
 *
 * The core's fallback (`core::search_cached`) walks the mirror and answers
 * the same shape the box's index does — `id`, `props.title`, the ten-line
 * preview as `value`/`body` — except it carries no `snippet`, and it marks
 * the whole reply `x-talebox-cached: 1` (`http.rs::local_search`). The store
 * dropped the header, so a mirror answer looked exactly like the box's own
 * index; and with no `snippet` the row looked like a title-only hit.
 *
 * These pin `rows_of` (`search_rows.js`): a cached row says `from this
 * device` and shows its preview, while a live answer is byte for byte what it
 * was — the box's `snippet`, or nothing on a title-only hit.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { rows_of } from "./search_rows.js"

const store = readFileSync(new URL("./store.js", import.meta.url), "utf8")

test("a cached answer says it is cached and carries its own words", () => {
	const [row] = rows_of([
		{
			id: "babab_dabab",
			value: "the lake map\nbring the stove",
			body: "the lake map\nbring the stove",
			props: { title: "Errands" },
			cached: true,
		},
	])
	assert.equal(row.title, "Errands")
	assert.equal(row.where, "the lake map\nbring the stove", "the preview is the where")
	assert.equal(row.when, "from this device", "the row says where the answer came from")
})

test("a live answer is exactly what it was", () => {
	const hits = rows_of([
		// A body hit: the box framed the line, and it is the where.
		{ id: "a", snippet: "…bring the lake map…", value: "whole field", props: { title: "A" } },
		// A title-only hit: the title is the where, even though the Well view
		// also carries a body preview (that must not start showing up).
		{ id: "b", value: "a body the box did not quote", props: { title: "B" } },
	])
	assert.equal(hits[0].where, "…bring the lake map…")
	assert.equal(hits[0].when, "")
	assert.equal(hits[1].where, undefined, "online, a title-only hit stays a title")
	assert.equal(hits[1].when, "")
	// A non-answer is an empty list, not a crash.
	assert.deepEqual(rows_of(undefined), [])
})

test("the store keeps the core's cached marker", () => {
	assert.match(
		store,
		/v\.headers\.get\("x-talebox-cached"\) !== "1"/,
		"the header the core's fallback sets is read, not dropped"
	)
	assert.match(
		store,
		/rows\.map\(\(row\) => \(\{ \.\.\.row, cached: true \}\)\)/,
		"and the answer says which rows it is about"
	)
})
