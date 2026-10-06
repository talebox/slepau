/**
 * The card corner's people (`faces.js`): a note is not a room, so the order
 * is stable and the speaker rule (`common/comps/face_order.js`) is not read;
 * you and `public` are never among the faces.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { photo_first, share_users } from "./faces.js"

test("the people a note is shared with: you out, public never one of them", () => {
	const access = [
		{ user: "public", access: "Read" },
		{ user: "nina", access: "Write" },
		{ user: "john", access: "Read" },
		{ user: "me", access: "Admin" },
		{ user: "nina", access: "Read" },
	]
	assert.deepEqual(
		share_users(access, "owner", "me"),
		["john", "nina", "owner"],
		"by name, public and you out, the owner in and no name twice"
	)
	// No owner named: nobody invented.
	assert.deepEqual(share_users([{ user: "bob", access: "Read" }], "", "me"), ["bob"])
	// A note with no shares is still the owner's.
	assert.deepEqual(share_users(undefined, "owner", "me"), ["owner"])
	assert.deepEqual(share_users(undefined, "", "me"), [])
})

test("a person with a face stands before one without", () => {
	const faces = [
		{ user: "bob", photo: undefined },
		{ user: "nina", photo: "p1" },
		{ user: "anna", photo: undefined },
	]
	assert.deepEqual(
		photo_first(faces).map((f) => f.user),
		["nina", "bob", "anna"],
		"the discs with a photo lead, the name order stands within each group"
	)
})
