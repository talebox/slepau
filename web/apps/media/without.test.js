import test from "node:test"
import assert from "node:assert/strict"
import { without } from "./librarian.js"

test("without leaves the what and tidies the seam", () => {
	assert.equal(without("Diego's trip here last weekend :)", "last weekend"), "Diego's trip here :)")
	assert.equal(without("Diego's polaroids in july 1999, the lake", "july 1999"), "Diego's polaroids, the lake")
	assert.equal(without("summer 1999", "summer 1999"), "summer 1999")
	assert.equal(without("the cats", null), "the cats")
})
