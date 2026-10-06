/**
 * The card corner's one rule (`faces.js`): **whose note this is** — the
 * owner's face, and none when the owner is you. The list of everyone a note is
 * shared with is not here; that lives in `ChunkDetails.svelte`'s own panel.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { owner_face } from "./faces.js"

test("the corner is the owner's face, and nobody else's", () => {
	assert.deepEqual(
		owner_face("owner", "me"),
		[{ user: "owner" }],
		"the owner's face is the whole corner"
	)
})

test("you are not shown your own note", () => {
	// With the face = the owner, every card in your own well would be you.
	assert.deepEqual(owner_face("me", "me"), [], "your own note wears no face")
})

test("a row with no owner draws none", () => {
	assert.deepEqual(owner_face(undefined, "me"), [], "no owner named")
	assert.deepEqual(owner_face("", "me"), [], "an empty name is nobody")
})

test("a note shared with six people still draws one face", () => {
	// The corner's rule never sees the shares — it takes the owner and you —
	// so no number of them can grow into a row of faces. Who else can see the
	// note is `ChunkDetails`'s list, one tap away.
	const shared_with = ["a", "b", "c", "d", "e", "f"].map((user) => ({
		user,
		access: "Read",
	}))
	assert.equal(shared_with.length, 6, "six people on the note")
	assert.deepEqual(
		owner_face("owner", "me"),
		[{ user: "owner" }],
		"the corner still names the owner alone"
	)
})
