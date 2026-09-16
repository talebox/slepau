/**
 * What a note says of itself on the card another note's `/x/{id}` link
 * turns into (`InlineNote.svelte`): the title the view carries, and one
 * breath of the **body** — a field, never a line read out of a text
 * (`docs/notes.md`).
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { excerpt_of } from "./inline_note.js"

test("an excerpt is the body in one breath", () => {
	const body = [
		"Pack **light**, see [the list](/x/babab_dabab) and (image/babab_babab_babab_babab)",
		"- socks",
		"- [ ] tent",
		"",
	].join("\n")
	assert.equal(excerpt_of(body), "Pack light, see the list and socks tent")
})

test("a long body is cut at a word with an ellipsis; an empty one is nothing", () => {
	const words = Array.from({ length: 60 }, (_, i) => `word${i}`).join(" ")
	const e = excerpt_of(words, 40)
	assert.ok(e.endsWith("…"), e)
	assert.ok(e.length <= 41, e)
	assert.ok(/word\d+…$/.test(e), `cut between words, not inside one: ${e}`)
	assert.equal(excerpt_of(""), undefined)
	assert.equal(excerpt_of("   \n"), undefined)
	assert.equal(excerpt_of(undefined), undefined)
})

test("code fences, html and a picture's markup don't leak into the card", () => {
	assert.equal(excerpt_of("```js\nlet a = 1\n```\n<b>bold</b> words"), "bold words")
	assert.equal(excerpt_of("![the sink](media/babab_babab_babab_babab) leaks"), "the sink leaks")
	assert.equal(excerpt_of("## Second\n> quoted\n1. first\n[x] done ~~gone~~ `code`"), "Second quoted first done gone code")
})

/**
 * **A `# ` line in a body is prose.** The card's own headline is the field
 * `props.title`; a heading somebody wrote deeper in the note is a heading,
 * and a `key: value` line is a line (`docs/notes.md` — the block is a
 * region of the value, and this is handed a body).
 */
test("a body's own heading and prop-shaped prose are just words", () => {
	assert.equal(excerpt_of("deadline: friday\nand socks"), "deadline: friday and socks")
	assert.equal(excerpt_of("Sub-heading words"), "Sub-heading words")
})
