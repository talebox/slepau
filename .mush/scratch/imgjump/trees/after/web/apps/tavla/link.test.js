/**
 * The room in the link (`lib/link.js`): the query a notice's click lands on
 * and the href every switch keeps in the address bar.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { ours, node_in, room_href, room_in, room_path } from "./lib/link.js"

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

/** A four-quint node key — the shape a message's link carries (`lib/ids.js`). */
const NODE = "babab_babab_babab_babab"

test("a query string names a message's node, and nothing else does", () => {
	assert.equal(node_in(`?n=${NODE}`), NODE)
	// The key is the box's own four-quint shape: a room id, a one-word key, a
	// five-word one, or anything with the wrong alphabet is nobody's message.
	assert.equal(node_in("?n=babab_dabab"), null, "two quints is a room, not a key")
	assert.equal(node_in("?n=babab"), null)
	assert.equal(node_in("?n=babab_babab_babab_babab_babab"), null)
	assert.equal(node_in("?n=BABAB_BABAB_BABAB_BABAB"), null)
	assert.equal(node_in("?n=babab-babab-babab-babab"), null, "the separator is an underscore")
	assert.equal(node_in("?n="), null)
	assert.equal(node_in("?c=babab_dabab"), null, "the room's own key names no message")
	assert.equal(node_in(""), null)
	assert.equal(node_in("?"), null)
	assert.equal(node_in(undefined), null)
	// Both legs ride one link, and each is read on its own.
	assert.equal(node_in(`?c=babab_dabab&n=${NODE}`), NODE)
	assert.equal(room_in(`?c=babab_dabab&n=${NODE}`), "babab_dabab")
})

test("the href a room writes carries no message — a node never rides to another chat", () => {
	// **Another island's `n=` is never stamped onto tavla**: the write side
	// builds the query from its own arguments, never from the bar it is in, so
	// a stray foreign key cannot survive a room write.
	assert.equal(room_href("/app/tavla", "babab_dabab"), "/app/tavla?c=babab_dabab")
	const [, search] = room_href("/app/tavla", "babab_dabab").split("?")
	assert.equal(node_in(`?${search}`), null, "what a room write leaves is no node")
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

test("tavla's own page, and only it", () => {
	assert.equal(ours("/app/tavla", "/app/tavla"), true)
	// A trailing slash is the same page; a prefix is a *segment* boundary, so
	// another island named like this one is not this one.
	assert.equal(ours("/app/tavla/", "/app/tavla"), true)
	assert.equal(ours("/app/tavla-two", "/app/tavla"), false)
	assert.equal(ours("/app/chunk/well/", "/app/tavla"), false)
	// The door shape is not this file's to know — the base says where tavla is.
	assert.equal(ours("/chunk/app", "/chunk/app"), true)
	assert.equal(
		ours("/app/tavla", ""),
		false,
		"a base no door named is nobody's page",
	)
})

// **The one that was wrong**: `store/views.js::keep_room` is a module-scope
// subscription, and the shell destroys the island, never the module graph — so
// a room that moved while chunk was on screen wrote chunk's own address bar.
test("a room is written on tavla's page and nowhere else", () => {
	const at = room_path("/app/chunk/well/", "hotom_zodan", "/app/tavla")
	assert.equal(at, null, "chunk's bar is left exactly as it was found")
	assert.equal(room_path("/app/tavla-two", "hotom_zodan", "/app/tavla"), null)
	assert.equal(room_path("/app/chunk/well/", null, "/app/tavla"), null)
})

test("tavla's own page gains the room", () => {
	const base = "/app/tavla"
	assert.equal(room_path(base, "babab_dabab", base), "/app/tavla?c=babab_dabab")
	// Below the base is still tavla's page — the room rides the path it is on.
	assert.equal(
		room_path(`${base}/`, "babab_dabab", base),
		`${base}/?c=babab_dabab`,
	)
	// A served door's own shape, so the base and not a literal is what decides.
	assert.equal(
		room_path("/chunk/app", "babab_dabab", "/chunk/app"),
		"/chunk/app?c=babab_dabab",
	)
	const [, search] = room_path(base, "lusab_babad", base).split("?")
	assert.equal(
		room_in(`?${search}`),
		"lusab_babad",
		"the read reads what was written",
	)
})

test("no room means no query, on tavla's page too", () => {
	const base = "/app/tavla"
	assert.equal(room_path(base, null, base), base)
	assert.equal(room_path(base, "", base), base)
})
