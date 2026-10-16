/**
 * **The two doors' one key rule** (`./keys.js`). The raw textarea
 * (`Edit.svelte`) and the field editor's body (`comps/FieldEditor.svelte`)
 * both bind `keypress` and `tab`, so the rule is pinned once here and the
 * bindings are pinned in each component's own lane (`edit_preview.test.js`
 * holds the parity between them). Two list behaviours are deliberate and
 * owner-approved: an ordered item's number is **counted on** on the next
 * line, and Enter on an **empty item leaves the list** (its marker goes, the
 * line's indent stays) instead of continuing forever.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { keypress, tab } from "./keys.js"

// ── Enter continues the list the caret's line is in ────────────────────────
/** Enter with a bare caret at `at` — the commonest keypress there is */
const enter = (v, at) => keypress(v, [at, at], "Enter")

test("Enter repeats a bullet's prefix on the next line", () => {
	const [next, caret] = enter("- one", 5)
	assert.equal(next, "- one\n- ")
	assert.deepEqual(caret, [8, 8], "the caret is on the new, empty item")
	// …and each checklist shape the raw door matched, exactly as it matched it
	assert.equal(enter("- [ ] one", 9)[0], "- [ ] one\n- [ ] ")
	assert.equal(enter("- [x] done", 10)[0], "- [x] done\n- [x] ")
	assert.equal(enter("- [-] doing", 11)[0], "- [-] doing\n- [-] ")
})

test("Enter counts an ordered prefix on — from the line's own number", () => {
	// The number counts from the line's own, not the list's first item: this
	// is a line rule with no look-up, and it is what the editors a person knows
	// (markdown's own, Google Docs) do.
	const [next, caret] = enter("1. one", 6)
	assert.equal(next, "1. one\n2. ")
	assert.deepEqual(caret, [10, 10], "the caret is on the new item")
	assert.equal(enter("1. [ ] one", 10)[0], "1. [ ] one\n2. [ ] ")
	assert.equal(enter("1. [x] done", 11)[0], "1. [x] done\n2. [x] ")
	assert.equal(enter("7. seven", 8)[0], "7. seven\n8. ")
	assert.equal(enter("99. ninety-nine", 15)[0], "99. ninety-nine\n100. ")
})

test("Enter keeps an indented item's indentation, and counts there too", () => {
	assert.equal(enter("\t- one", 6)[0], "\t- one\n\t- ")
	assert.equal(enter("  - one", 7)[0], "  - one\n  - ")
	assert.equal(enter("\t1. one", 7)[0], "\t1. one\n\t2. ")
})

test("Enter on an empty item leaves the list — the marker goes, the line stays", () => {
	// An empty item is a line that is *only* its item, whitespace aside. Enter
	// takes the marker (and its checkbox) and leaves the line bare — no new
	// line, because leaving a list is not another item — and the caret sits
	// where the marker was.
	assert.deepEqual(enter("- ", 2), ["", [0, 0]])
	assert.deepEqual(enter("1. ", 3), ["", [0, 0]])
	assert.deepEqual(enter("- [ ] ", 6), ["", [0, 0]])
	assert.deepEqual(enter("- [x] ", 6), ["", [0, 0]])
	// A middle line leaves the blank it already had
	assert.deepEqual(enter("- one\n- \n- two", 8), ["- one\n\n- two", [6, 6]])
})

test("an empty item keeps its indentation — one step, the marker only", () => {
	// The rule is a line rule and never looks at the list's other items, so it
	// cannot know a parent's indent to outdent to. It takes the marker only,
	// and the line's own column stays (the same promise the number rule makes).
	assert.deepEqual(enter("\t- ", 3), ["\t", [1, 1]])
	assert.deepEqual(enter("    - ", 6), ["    ", [4, 4]])
	assert.deepEqual(enter("\t\t1. ", 5), ["\t\t", [2, 2]])
})

test("a line with anything after its prefix is not an empty item", () => {
	// The whole line is what decides emptiness; the slice up to the caret is
	// what continues, so a caret right after the prefix in a line with content
	// continues it rather than leaving the list.
	assert.equal(enter("- one", 2)[0], "- \n- one")
	assert.equal(enter("1. one", 3)[0], "1. \n2. one")
})

test("Enter on a line that is not a list is the browser's", () => {
	assert.equal(enter("hello", 5), null)
	assert.equal(enter("", 0), null)
	assert.equal(enter("a\nnot a list", 12), null)
	// A bare "-" with no space is not an item, and neither is "* "
	assert.equal(enter("-", 1), null)
	assert.equal(enter("* one", 5), null)
})

test("Enter with a selection is the browser's — the raw door's own order", () => {
	// `keypress`'s early return for a selection is why Enter replaces the
	// selection with a newline in a browser, as it always did in the raw door.
	assert.equal(keypress("abc", [0, 3], "Enter"), null)
})

test("Enter repeats the prefix up to the caret, not the whole line", () => {
	// The raw door matched `v.substring(lineStart, selection[0])`, so a caret
	// in the middle of an item continues what is before it.
	assert.equal(enter("- one", 3)[0], "- o\n- ne")
})

test("a caret at a line's start reads nothing before it", () => {
	// The slice up to the caret is empty, so a line with content is the
	// browser's at its first column...
	assert.equal(enter("- one", 0), null)
	assert.equal(enter("x\n- one", 2), null)
	// ...while an item that is *only* its prefix leaves the list from anywhere
	// in it, the caret's own column included.
	assert.equal(enter("- ", 0)[0], "")
})

// ── a selection wraps in its pair ──────────────────────────────────────────
test("every opening key wraps the selection and leaves it selected inside", () => {
	const PAIRS = [
		["*", "*"],
		["_", "_"],
		['"', '"'],
		["`", "`"],
		["'", "'"],
		["[", "]"],
		["(", ")"],
		["{", "}"],
		["<", ">"],
	]
	for (const [open, close] of PAIRS) {
		const [next, caret] = keypress("abc", [0, 3], open)
		assert.equal(next, `${open}abc${close}`, `'${open}' wraps in '${close}'`)
		assert.deepEqual(caret, [1, 4], `'${open}': the caret is inside the pair`)
		assert.equal(next.slice(caret[0], caret[1]), "abc", "the selection is kept")
	}
})

test("a wrap around a selection inside a line leaves its neighbours alone", () => {
	const v = "x abc y"
	const [next, caret] = keypress(v, [2, 5], "(")
	assert.equal(next, "x (abc) y")
	assert.deepEqual(caret, [3, 6])
	assert.equal(next.slice(caret[0], caret[1]), "abc")
})

test("a key that opens nothing leaves a selection to the browser", () => {
	assert.equal(keypress("abc", [0, 3], "z"), null)
	assert.equal(keypress("abc", [0, 3], "7"), null)
})

// ── Tab steps a line, or a block of them ───────────────────────────────────
test("Tab at a bare caret inserts a tab and leaves the caret after it", () => {
	const [next, caret] = tab("ab", [1, 1])
	assert.equal(next, "a\tb")
	assert.deepEqual(caret, [2, 2], "the caret is after the tab, not over it")
})

test("Tab over a selection steps every line in and keeps the block selected", () => {
	const v = "one\ntwo\n"
	const [next, caret] = tab(v, [0, 7])
	assert.equal(next, "\tone\n\ttwo\n")
	assert.deepEqual(caret, [0, 9])
	assert.equal(next.slice(caret[0], caret[1]), "\tone\n\ttwo")
	// …and Shift+Tab is the same block stepping back out
	const [back] = tab(next, caret, { outdent: true })
	assert.equal(back, v)
})

test("Shift+Tab at a bare caret steps its own line out", () => {
	// The raw door's `|| e.shiftKey`: a bare Shift+Tab still moves the line
	assert.equal(tab("\tone\n", [3, 3], { outdent: true })[0], "one\n")
})
