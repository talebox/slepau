/**
 * The composer's keymap (`lib/env.js`), held without a browser.
 *
 * One rule for two readers — `Composer.svelte`'s send and `UserMessage.svelte`'s
 * edit box — and the platform fact behind it: a touch keyboard cannot spell
 * Shift+Enter, so there Enter is a newline and the visible Send button is the
 * send. `lib/env.js` reads `window` once, at module load, so the two keyboards
 * are two imports (a query makes a second module instance).
 */
import { test } from "node:test"
import assert from "node:assert/strict"

const load = (touch) => {
	globalThis.window = { matchMedia: () => ({ matches: touch }) }
	return import(`./lib/env.js?touch=${touch}`)
}

const desk = await load(false)
const finger = await load(true)
const key = (k, shiftKey = false) => ({ key: k, shiftKey })

test("Enter sends on a desk; Shift+Enter is the platform's own newline", () => {
	assert.ok(desk.sends_on_enter(key("Enter")))
	assert.ok(!desk.sends_on_enter(key("Enter", true)), "Shift+Enter is a newline, not a send")
	assert.ok(!desk.sends_on_enter(key("a")), "any other key is the field's own")
	assert.ok(!desk.sends_on_enter({}), "a key event with no key at all is not a send")
	assert.ok(!desk.touch, "this keyboard has a pointer")
})

test("a touch keyboard has no Shift+Enter, so Enter is a newline there", () => {
	assert.ok(finger.touch, "the keyboard is a finger's")
	assert.ok(!finger.sends_on_enter(key("Enter")), "the visible Send button is the send")
})
