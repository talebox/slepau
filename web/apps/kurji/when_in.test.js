import test from "node:test"
import assert from "node:assert/strict"
import { when_in } from "./librarian.js"

test("when_in reads a when out of a whole sentence, at its precision", () => {
	assert.deepEqual(when_in("Diego's trip in july 1999 :)"), { date: "1999-07", words: "july 1999" })
	assert.deepEqual(when_in("summer 1999 at the lake"), { date: "1999-07", words: "summer 1999" })
	assert.deepEqual(when_in("Diego came over in 2019"), { date: "2019", words: "2019" })
	assert.deepEqual(when_in("scans from 1999-07-04, the lake"), { date: "1999-07-04", words: "1999-07-04" })
	assert.equal(when_in("the polaroids from july 4th 1999")?.date, "1999-07-04")
	assert.equal(when_in("yesterday with the cats")?.date?.length, 10)
	assert.equal(when_in("my cats, no idea when"), null)
	assert.equal(when_in(""), null)
})
