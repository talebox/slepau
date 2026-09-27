/**
 * The chat's own silence (`docs/ui/plan.md` §The chat's own silence).
 *
 * **In tavla the only words on screen are the conversation itself**: people's
 * names, a chat's title, the last line, numbers. State, feedback and acts are
 * mark, shape, colour, motion — a mark a person reads without reading. This
 * file pins the places that used to talk and now don't, so a later pass that
 * re-adds a sentence has to delete a test to do it.
 *
 * What stays, on purpose: a panel's head and a field's placeholder (a surface
 * a person deliberately opened may name its items), any menu, the effort
 * mark's level word (the owner's own call), and every failure's words — a
 * failure is never silent.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const src = readFileSync(new URL("./App.svelte", import.meta.url), "utf8")
const picker = readFileSync(new URL("./Picker.svelte", import.meta.url), "utf8")

/** The template only — the scripts and the stylesheet out of the way. */
const markup = src
	.slice(src.lastIndexOf("</script>") + "</script>".length)
	.split("<style>")[0]

test("a chat list carries dates, not day words and not \"ago\"", () => {
	assert.ok(!/conv-group/.test(src), "no TODAY/YESTERDAY headings anywhere")
	assert.ok(!/"Today"/.test(src), "and no day label left to draw")
	// The row's own stamp is the date the pure rule answers (`time.test.js`),
	// and the message band's relative phrase (`PassedSince`) is not this
	// file's any more — it is the next pass and it is painted there.
	assert.match(markup, /\{stamp\(row\.at\)\}/, "the row shows a date")
	assert.match(markup, /\{stamp\(hit\.at\)\}/, "…and so does a search hit")
	assert.ok(!/PassedSince/.test(src), "the relative phrase left the drawer")
})

test("the empty list is a pulse with its words in the title", () => {
	assert.match(src, /class="conv-wait"/, "the placeholder is drawn")
	assert.ok(!/Nothing yet/.test(src), "and it does not say \"nothing yet\"")
	assert.match(src, /title=\{unanswered\}/, "the not-yet-answered words are a title")
	assert.match(src, /class:off=\{\$socket_status\$\}/, "a box that cannot be reached stops it")
	assert.ok(/conv-wait\.off span/.test(src), "…and the stillness is styled")
})

test("search says \"nothing matches\" as a mark, and never hides a refusal", () => {
	assert.ok(!/Nothing matches\.<\/p>/.test(markup), "no sentence stands in the results")
	assert.match(markup, /title="Nothing matches\."/, "the words are the mark's title")
	assert.match(markup, /title="Couldn't search just now\."/, "a refused search keeps its words")
	assert.match(markup, /class="conv-mark"/, "and the empty result is a struck magnifier")
})

test("Send, Stop and compose are marks; their words are the title", () => {
	assert.ok(!/>\s*Send\s*</.test(markup), "no Send word")
	assert.ok(!/>Stop</.test(markup), "no Stop word")
	assert.match(markup, /title="Send"\s+aria-label="Send"/, "the paper plane says so in words")
	assert.match(markup, /title="Stop" aria-label="Stop"/, "and the square does too")
	assert.match(markup, /class="send-mark"/)
	assert.match(markup, /class="stop-mark"/)
	assert.match(markup, /title="New chat" aria-label="New chat" on:click=\{open_compose\}>✎<\/button>/)
})

test("the picker's empty roster says nothing; its failure keeps its sentence", () => {
	assert.ok(!/It's just you here/.test(picker), "an empty roster is the shape of the answer")
	assert.match(picker, /Couldn't load people just now\./, "a refused roster is never silent")
})
