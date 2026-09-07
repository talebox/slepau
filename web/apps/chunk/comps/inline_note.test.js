/**
 * What a note says of itself on the card another note's `/x/{id}` link
 * turns into (`InlineNote.svelte`): its title, and one breath of its words.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { excerpt_of } from "./inline_note.js"
import { title_of } from "../pages/history.js"

test("an excerpt is the note's words after the title, in one breath", () => {
	const note = [
		"# Trip",
		"share: ann r",
		"",
		"Pack **light**, see [the list](/x/babab_dabab) and (image/babab_babab_babab_babab)",
		"- socks",
		"- [ ] tent",
	].join("\n")
	assert.equal(title_of(note), "Trip")
	assert.equal(excerpt_of(note), "Pack light, see the list and socks tent")
})

test("a long note is cut at a word with an ellipsis; a title alone is nothing", () => {
	const words = Array.from({ length: 60 }, (_, i) => `word${i}`).join(" ")
	const e = excerpt_of(`# T\n${words}`, 40)
	assert.ok(e.endsWith("…"), e)
	assert.ok(e.length <= 41, e)
	assert.ok(/word\d+…$/.test(e), `cut between words, not inside one: ${e}`)
	assert.equal(excerpt_of("# Only a title\n"), undefined)
	assert.equal(excerpt_of(""), undefined)
	assert.equal(excerpt_of(undefined), undefined)
})

test("code fences, html and a picture's markup don't leak into the card", () => {
	assert.equal(excerpt_of("# T\n```js\nlet a = 1\n```\n<b>bold</b> words"), "bold words")
	assert.equal(excerpt_of("# T\n![the sink](media/babab_babab_babab_babab) leaks"), "the sink leaks")
	assert.equal(excerpt_of("# T\n## Second\n> quoted\n1. first\n[x] done ~~gone~~ `code`"), "Second quoted first done gone code")
})
