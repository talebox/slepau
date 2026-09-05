import test from "node:test"
import assert from "node:assert/strict"
import { ts_of_when } from "./librarian.js"

test("ts_of_when is noon UTC of the day, the 1st for a month or a year", () => {
	assert.equal(ts_of_when("1999-07-04"), Date.UTC(1999, 6, 4, 12) / 1000)
	assert.equal(ts_of_when("1999-07"), Date.UTC(1999, 6, 1, 12) / 1000)
	assert.equal(ts_of_when("1999"), Date.UTC(1999, 0, 1, 12) / 1000)
	assert.equal(ts_of_when("nope"), undefined)
	assert.equal(ts_of_when(null), undefined)
})
