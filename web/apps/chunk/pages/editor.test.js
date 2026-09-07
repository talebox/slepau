/**
 * Tab over a selection (docs/timeline.md Phase 3 chores: `Edit.svelte`'s
 * "Action not implemented yet"): the lines step in, Shift+Tab steps them
 * out, and the block stays selected.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { indent_selection } from "./editor.js"

const v = "# List\none\ntwo\nthree\n"

test("tab over a selection indents every line it touches and keeps the block selected", () => {
	// "one" through the middle of "two"
	const s0 = v.indexOf("one") + 1
	const s1 = v.indexOf("two") + 1
	const [out, sel] = indent_selection(v, [s0, s1])
	assert.equal(out, "# List\n\tone\n\ttwo\nthree\n")
	assert.equal(out.slice(sel[0], sel[1]), "\tone\n\ttwo")
})

test("a selection ending at a line's start leaves that line alone", () => {
	const s0 = v.indexOf("one")
	const s1 = v.indexOf("three")
	const [out, sel] = indent_selection(v, [s0, s1])
	assert.equal(out, "# List\n\tone\n\ttwo\nthree\n")
	assert.equal(out.slice(sel[0], sel[1]), "\tone\n\ttwo")
})

test("shift+tab steps the lines back out — a tab, or up to four spaces", () => {
	const indented = "# List\n\tone\n    two\n  three\nfour\n"
	const s0 = indented.indexOf("\tone")
	const s1 = indented.indexOf("four")
	const [out, sel] = indent_selection(indented, [s0, s1], { outdent: true })
	assert.equal(out, "# List\none\ntwo\nthree\nfour\n")
	assert.equal(out.slice(sel[0], sel[1]), "one\ntwo\nthree")
	// A line already at the margin stays put
	assert.equal(indent_selection("a\nb", [0, 3], { outdent: true })[0], "a\nb")
})

test("a caret with no selection moves its own line", () => {
	const s = v.indexOf("two") + 2
	const [out, sel] = indent_selection(v, [s, s])
	assert.equal(out, "# List\none\n\ttwo\nthree\n")
	assert.equal(out.slice(sel[0], sel[1]), "\ttwo")
	const [back] = indent_selection(out, [sel[0], sel[0]], { outdent: true })
	assert.equal(back, v)
})

test("the last line, with no newline after it, indents too", () => {
	const [out, sel] = indent_selection("a\nb", [2, 3])
	assert.equal(out, "a\n\tb")
	assert.deepEqual(sel, [2, 4])
})
