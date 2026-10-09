/**
 * Tab over a selection (docs/timeline.md Phase 3 chores: `Edit.svelte`'s
 * "Action not implemented yet"): the lines step in, Shift+Tab steps them
 * out, and the block stays selected.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { indent_selection, splice_selection } from "./editor.js"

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

// ── the typeout splice, shared by both doors ─────────────────────────────
// The raw textarea's `editor_typeout` and the field editor's `typeout` land
// words by this one rule; an emoji or a media embed has no second path.

test("a typeout with a caret inserts there and leaves the words selected", () => {
	const v = "With no draft"
	const [out, sel] = splice_selection(v, [4, 4], "**")
	assert.equal(out, "With** no draft")
	// The raw `editor_typeout`'s own rule: the caret's end grows by the
	// insert's length, so the words that just landed are the selection.
	assert.deepEqual(sel, [4, 6])
	assert.equal(out.slice(sel[0], sel[1]), "**")
})

test("a typeout with a selection replaces it instead of appending", () => {
	// "draft" is replaced: the words do not land next to it, they land in
	// its place — the rule the media branch's one-file case relies on.
	const v = "With no draft here"
	const s0 = v.indexOf("draft")
	const [out, sel] = splice_selection(v, [s0, s0 + 5], "/kurji/abc")
	assert.equal(out, "With no /kurji/abc here")
	assert.deepEqual(sel, [s0, s0 + 10])
	assert.equal(out.slice(sel[0], sel[1]), "/kurji/abc")
})

test("a typeout at either end never eats a character", () => {
	assert.deepEqual(splice_selection("abc", [0, 0], "X"), ["Xabc", [0, 1]])
	assert.deepEqual(splice_selection("abc", [3, 3], "X"), ["abcX", [3, 4]])
	assert.deepEqual(splice_selection("", [0, 0], "😀"), ["😀", [0, 2]])
	// The whole text selected: the body becomes the words alone
	assert.deepEqual(splice_selection("abc", [0, 3], "X"), ["X", [0, 1]])
})
