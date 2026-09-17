/**
 * The room in the link (`lib/link.js`): the query a notice's click lands on
 * and the href every switch keeps in the address bar.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { room_href, room_in } from "./lib/link.js"

test("a query string names a room, and nothing else does", () => {
	assert.equal(room_in("?c=babab_dabab"), "babab_dabab")
	// The box's ids are two proquints: anything else is nobody's room, and a
	// device that believed it would sit on an empty chat forever.
	assert.equal(room_in("?c=dabab"), null)
	assert.equal(room_in("?c=babab_dabab-extra"), null)
	assert.equal(room_in("?c=babab-dabab"), null, "the separator is an underscore")
	assert.equal(room_in("?c=BABAB_DABAB"), null)
	assert.equal(room_in("?c="), null)
	assert.equal(room_in("?other=babab_dabab"), null)
	assert.equal(room_in(""), null)
	assert.equal(room_in("?"), null)
	assert.equal(room_in(undefined), null)
	// Other keys ride along untouched; the room is still read.
	assert.equal(room_in("?x=1&c=babab_dabab"), "babab_dabab")
})

test("the href a room is: the path, and the room when there is one", () => {
	assert.equal(room_href("/app/tavla", "babab_dabab"), "/app/tavla?c=babab_dabab")
	// A draft has no place of its own — and no invented id.
	assert.equal(room_href("/app/tavla", null), "/app/tavla")
	assert.equal(room_href("/app/tavla", ""), "/app/tavla")
	assert.equal(room_href(""), "")
})

test("what the href writes is what room_in reads", () => {
	const href = room_href("/app/tavla", "lusab_babad")
	const [, search] = href.split("?")
	assert.equal(room_in(`?${search}`), "lusab_babad")
})
