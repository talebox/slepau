/**
 * The browser's half of the Rust↔TS seam.
 *
 * `chunk.ts` is written by `slepau/chunk/src/socket.rs`'s table
 * (`socket::table::the_browsers_copy_is_fresh`, which rewrites it and fails
 * when it was stale). This is the other end: the strings the builders
 * actually produce, spelled out, so a rename that regenerates cleanly on the
 * Rust side still has to face the wire here.
 *
 * The list mirrors `every_name_a_client_sends_still_resolves` on purpose. If
 * the two ever disagree, one of them is describing a wire that no longer
 * exists.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { CHUNK } from "./chunk.ts"

const ID = "babab_dabab"

test("the builders produce the names chunk answers", () => {
	assert.equal(CHUNK.chunks, "chunks")
	assert.equal(CHUNK.note(ID), `chunks/${ID}`)
	assert.equal(CHUNK.value(ID), `chunks/${ID}/value`)
	assert.equal(CHUNK.value_diff(ID), `chunks/${ID}/value/diff`)
	assert.equal(CHUNK.history(ID), `chunks/${ID}/history`)
	assert.equal(CHUNK.history_step(ID, 0), `chunks/${ID}/history/0`)
	assert.equal(CHUNK.view_notes, "views/notes")
	assert.equal(CHUNK.view_conflicts, "views/conflicts")
	assert.equal(CHUNK.view_trash, "views/trash")
	assert.equal(CHUNK.user, "user")
	assert.equal(CHUNK.sealed, "sealed")
	assert.equal(CHUNK.union_pickup, "union/pickup")
	assert.equal(CHUNK.union_offer, "union/offer")
	assert.equal(CHUNK.union_cargo, "union/cargo")
	assert.equal(CHUNK.union_registers, "union/registers")
	assert.equal(CHUNK.union_blobs, "union/blobs")
})

test("a rooted view leaves the segment off rather than sending `undefined`", () => {
	// The two shapes `Well.svelte` and `Graph.svelte` build by hand today —
	// `"views/well" + (id ? "/" + id : "")`.
	assert.equal(CHUNK.view_well(), "views/well")
	assert.equal(CHUNK.view_well(undefined), "views/well")
	assert.equal(CHUNK.view_well(null), "views/well")
	assert.equal(CHUNK.view_well(ID), `views/well/${ID}`)
	assert.equal(CHUNK.view_graph(), "views/graph")
	assert.equal(CHUNK.view_graph(ID), `views/graph/${ID}`)
	// **The screen's two rows** (`docs/vidni.md` §7.1): the picker's list is
	// `stage`, the screen's echo is `stage/{device}`, and a hand's intent is
	// `cue/{device}`. `screens` is gone: one row for both writers was the bug.
	assert.equal(CHUNK.stages, "stage")
	assert.equal(CHUNK.stage(ID), `stage/${ID}`)
	// **the pose is the one intent left** (`docs/vidni.md` §7.10), and it has a
	// row of its own: a hand asks a *device* to become a hand, which is not the
	// room's state and cannot ride the room's row
	assert.equal(CHUNK.pose(ID), `pose/${ID}`)
	assert.equal(CHUNK.cue, undefined, "the cue row died with the verbs")
	assert.equal(CHUNK.screens, undefined, "the one-row cue's list is gone")
	assert.equal(CHUNK.screen, undefined, "…and so is its row")
})

test("the refusals are not in the browser's copy", () => {
	// `chunks/{id}/value/{under}` and its siblings exist so chunk's arm can
	// say *why* a name is wrong. They are ways of getting a name wrong, and
	// handing a store a builder for one would be an invitation.
	for (const key of ["value_under", "history_under", "note_under", "views"])
		assert.equal(CHUNK[key], undefined, `${key} should not be exported`)
})
