/**
 * The emoji door's rules, held without a browser (`lib/emoji.js`): **which
 * door the composer row offers** and **where a picked emoji lands**. Both are
 * pure — a width in, a door out; text and a selection in, text and a caret
 * out — which is why they live in a lib at all (the component is
 * `Attach.svelte`'s markup, and its own cell mounts it).
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { EMOJI_BUTTON_AT, emoji_door, insert_at } from "./lib/emoji.js"

test("the door reads width: a narrow row holds the clip longer, a wide one gets a mark", () => {
	// **A space question, so width decides** (`lib/emoji.js`'s head): a phone
	// keeps the row's four boxes and finds emoji in the clip's long-press; a
	// desk has room for a button beside it.
	assert.equal(emoji_door(375), "press", "a phone keeps the row's boxes")
	assert.equal(emoji_door(EMOJI_BUTTON_AT - 1), "press", "one px short of the line is still narrow")
	assert.equal(emoji_door(EMOJI_BUTTON_AT), "button", "at the line the mark fits")
	assert.equal(emoji_door(1280), "button")
	// A width this build cannot read is never a reason to offer no door.
	assert.equal(emoji_door(undefined), "press")
	assert.equal(emoji_door(NaN), "press")
})

test("an emoji lands at the caret, replacing the selection", () => {
	// "😀" is two UTF-16 code units, so the caret follows both.
	assert.deepEqual(insert_at("hello", 5, 5, "😀"), { text: "hello😀", caret: 7 })
	assert.deepEqual(insert_at("hello", 0, 0, "😀"), { text: "😀hello", caret: 2 })
	// A selection is replaced, the way typing would — not appended after it.
	assert.deepEqual(insert_at("heyo", 2, 4, "😀"), { text: "he😀", caret: 4 })
	// No live selection (an unfocused field, a test) appends: a caret at the end.
	assert.deepEqual(insert_at("hello", undefined, undefined, "😀"), { text: "hello😀", caret: 7 })
	assert.deepEqual(insert_at("", null, null, "😀"), { text: "😀", caret: 2 })
})
