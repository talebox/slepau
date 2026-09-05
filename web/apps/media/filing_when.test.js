import test from "node:test"
import assert from "node:assert/strict"
import { when_of } from "./filing.js"

test("when_of reads a date the way a person writes it", () => {
	assert.equal(when_of("1999"), "1999")
	assert.equal(when_of("1999-7"), "1999-07")
	assert.equal(when_of("1999/07/04"), "1999-07-04")
	assert.equal(when_of("July 1999"), "1999-07")
	assert.equal(when_of("jul 1999"), "1999-07")
	assert.equal(when_of("1999 october"), "1999-10")
	assert.equal(when_of("summer 1999"), "1999-07")
	assert.equal(when_of("Fall 2003"), "2003-10")
	assert.equal(when_of("July 4th 1999"), "1999-07-04")
	assert.equal(when_of("4 july 1999"), "1999-07-04")
	assert.equal(when_of("nonsense"), null)
	assert.equal(when_of("1999-13"), null)
	assert.equal(when_of(""), null)
})
