/**
 * **The screen's stage, without a browser** (`docs/vidni.md` §3): what the cue
 * decided decides the layer, a change of record makes a new layer, and the
 * stage never holds more than two. `Vidni.svelte` owns the pixels; these are
 * its rules, so a broken stage fails without a chromium in the room.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { FADE, LAYERED, next_layers } from "./vidni.js"

const sound = (id, extra = {}) => ({
	mode: "sound",
	item: { key: id, id, title: id, cover: `/kurji/kurji/${id}?type=image/webp&max=500_2`, ...extra },
})

test("idle holds no layer; a sound, a video, a note and an unknown each hold one", () => {
	assert.deepEqual(next_layers([], { mode: "idle", item: null }), { layers: [], added: null })
	assert.deepEqual(LAYERED, ["sound", "video", "note", "unknown"])
	for (const mode of LAYERED) {
		const state = { mode, item: { key: `${mode}:x`, id: "x" } }
		const first = next_layers([], state)
		assert.equal(first.layers.length, 1, mode)
		assert.equal(first.added, `${mode}:x`)
	}
})

test("a change of record is a new layer; a pause is the same layer refreshed", () => {
	const a = sound("a")
	const first = next_layers([], a)
	assert.deepEqual(first.layers.map((l) => l.key), ["a"])
	assert.equal(first.added, "a")

	// the same record again — playing flips, the title arrives: same layer
	const again = next_layers(first.layers, sound("a", { title: "a, named" }))
	assert.equal(again.added, null)
	assert.equal(again.layers.length, 1)
	assert.equal(again.layers[0].item.title, "a, named")

	// a different record: the top one leaves, the new one arrives
	const b = next_layers(again.layers, sound("b"))
	assert.equal(b.added, "b")
	assert.deepEqual(
		b.layers.map((l) => `${l.key}:${l.leaving ? "leaving" : "top"}`),
		["a:leaving", "b:top"],
	)

	// …and a third record while `a` is still fading keeps at most two
	const c = next_layers(b.layers, sound("c"))
	assert.equal(c.layers.length, 2)
	assert.deepEqual(c.layers.map((l) => l.key), ["b", "c"])
})

test("stopping empties the stage, so the gear is what is left", () => {
	const a = next_layers([], sound("a"))
	assert.deepEqual(next_layers(a.layers, { mode: "idle", item: null }), {
		layers: [],
		added: null,
	})
})

test("the fade is two seconds", () => {
	assert.equal(FADE, 2000)
})
