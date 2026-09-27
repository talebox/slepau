import { test } from "node:test"
import assert from "node:assert/strict"

import { is_id, mint_id, quint } from "./lib/ids.js"

test("a word is five letters, consonant-vowel through", () => {
	assert.equal(quint(0), "babab")
	assert.equal(quint(0xffff), "zuzuz")
	// The proquint paper's example: 127.0.0.1 is lusab_babad.
	assert.equal(`${quint(0x7f00)}_${quint(0x0001)}`, "lusab_babad")
})

test("a minted id is two words joined by an underscore, and fresh each time", () => {
	const shape = /^[bdfghjklmnprstvz][aiou][bdfghjklmnprstvz][aiou][bdfghjklmnprstvz]_[bdfghjklmnprstvz][aiou][bdfghjklmnprstvz][aiou][bdfghjklmnprstvz]$/
	const ids = new Set()
	for (let i = 0; i < 50; i++) {
		const id = mint_id()
		assert.equal(id.length, 11)
		assert.match(id, shape)
		ids.add(id)
	}
	assert.equal(ids.size, 50)
})

test("a minted id passes is_id", () => {
	for (let i = 0; i < 50; i++) assert.ok(is_id(mint_id()))
})

test("is_id refuses anything that is not two proquints joined by an underscore", () => {
	assert.ok(is_id("babab_dabab"))
	assert.ok(is_id("lusab_babad"))
	for (const no of ["babab", "BABAB_DABAB", "babab-dabab", "babab_dabab ", "", null, undefined])
		assert.equal(is_id(no), false, `${JSON.stringify(no)} is nobody's id`)
})
