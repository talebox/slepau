/**
 * **The card registry's contract: a name resolves to a renderer, anything
 * else is `undefined` — the plain sentence.**
 *
 * A notification says `{card: "upload"}`, never `{card: Upload}`: a shared
 * store that imported a view is what took lane 2 down (`beba0b6d`:
 * `stores/media.ts` → `comps/Upload.svelte`, an unknown extension to the
 * lane's loader), and the same import in the stack would carry the owning
 * island's whole closure into every island that mounts it. The stack resolves
 * the name at render time (`notifications.test.js` pins that), and an unknown
 * name is not an error — it is the sentence the notification would have been
 * anyway.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { card_of, register_card } from "./cards.js"

class Fake {}

test("a registered name resolves to the component that was named", () => {
	register_card("fake", Fake)
	assert.equal(card_of("fake"), Fake)
})

test("a name no stack registered is undefined — the plain sentence", () => {
	assert.equal(card_of("never-registered"), undefined)
})

test("the old shape — a component value, or no card at all — is undefined too", () => {
	// A store handing the renderer itself would compile and then draw nothing:
	// the registry only ever answers to a string the stack was given.
	assert.equal(card_of(Fake), undefined)
	assert.equal(card_of(undefined), undefined)
})
