/**
 * **The background-sound wish** (`background.js`, `@stores/background`), held
 * without a browser: one boolean, **on by default**, kept on the device and
 * read live by `@stores/sound`'s gate.
 *
 * What this pins is the whole contract: a device that never said keeps playing
 * (nobody's session changes), junk is a device that never said, a written wish
 * outlives the page, and a store that refuses even to be read degrades to ON
 * rather than throwing out of the element's own tick.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { KEY, background$, held, keep, turn } from "./background.js"

/** A device's store, in memory: two methods, the shape `localStorage` shows. */
function store() {
	const kept = new Map()
	return {
		getItem: (k) => (kept.has(k) ? kept.get(k) : null),
		setItem: (k, v) => kept.set(k, String(v)),
		removeItem: (k) => kept.delete(k),
	}
}

test("a device that never said keeps playing: absent is ON", () => {
	const said = store()
	assert.deepEqual(held(said), { on: true }, "the empty store is today's behaviour")
	assert.deepEqual(held(undefined), { on: true }, "and so is no store at all")
	assert.equal(get(background$), true, "the store the page reads starts on")
})

test("junk is a device that never said — never a throw, never an OFF", () => {
	const said = store()
	for (const junk of ["", "not json", "null", "[]", '"on"', '{"on":"off"}', "{}", "17"]) {
		said.setItem(KEY, junk)
		assert.deepEqual(held(said), { on: true }, `${JSON.stringify(junk)} is nobody's word`)
	}
	// A JSON object is not enough: the wish is a boolean or it is silence.
	said.setItem(KEY, JSON.stringify({ on: false, other: 1 }))
	assert.deepEqual(held(said), { on: false }, "a real OFF is read, and only the wish")
})

test("the wish is device-local: a written OFF survives a reload", () => {
	const said = store()
	assert.equal(turn(false, said), false)
	assert.deepEqual(held(said), { on: false }, "a new page reads the same device store")
	assert.equal(get(background$), false, "and the live store was told, no reload needed")
	assert.equal(turn(true, said), true, "the flip back is one tap")
	assert.deepEqual(held(said), { on: true })
	assert.equal(get(background$), true)
	// The tap is a toggle of what is held, not of what the caller hoped.
	assert.equal(turn(0, said), false, "only `true` is on")
	assert.equal(held(said).on, false)
	keep(true, said)
	assert.deepEqual(held(said), { on: true }, "keep is the bare write, turn is the whole tap")
})

test("a store that refuses even to be read is a device that never said", () => {
	// `@stores/sound` calls `held`-by-way-of-the-store from the element's own
	// `timeupdate`, so a page where touching `localStorage` throws (a
	// sandboxed frame) must degrade to ON, not break the sound.
	const had = Object.getOwnPropertyDescriptor(globalThis, "localStorage")
	try {
		Object.defineProperty(globalThis, "localStorage", {
			configurable: true,
			get() {
				throw new Error("storage is off")
			},
		})
		assert.deepEqual(held(), { on: true }, "the honest default")
		assert.equal(turn(false), false, "a refused write still answers the tap")
		assert.deepEqual(held(), { on: true }, "…and leaves the honest default it could not change")
	} finally {
		if (had) Object.defineProperty(globalThis, "localStorage", had)
		else delete globalThis.localStorage
		turn(true)
	}
})
