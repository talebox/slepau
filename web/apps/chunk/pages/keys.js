/**
 * **The keys the two doors share** — a pure module beside `./editor.js`, and
 * for the same reason: `node --test` can hold a rule the editors bind.
 *
 * The note has two writing doors (`docs/notes.md`, "The touch editor"): the
 * raw textarea (`pages/Edit.svelte`) and the field editor's body
 * (`comps/FieldEditor.svelte`). Until now only the raw one carried the key
 * rules — they lived inline in `Edit.svelte`'s `keydown`/`keypress` — so
 * pressing Enter on a line that already starts `- ` continued the list in the
 * raw door and did nothing in the field door (the owner's report). The rules
 * are here once, and **both controls bind these two functions**: one rule,
 * two bindings, no copy to drift.
 *
 * `keypress` is the whole rule for a printable key — a selection wraps in its
 * pair, and Enter continues the list item the caret's line is — and `tab` is
 * the Tab rule. Each answers `[next_value, [caret_start, caret_end]]`, or
 * `null` when the key is not theirs; the caller reads the control, writes the
 * value and the caret back, and decides whether the event is the browser's or
 * a `preventDefault` (`keys.test.js`).
 *
 * **Two list behaviours are deliberate, and the owner approved both** (they
 * were the raw door's quirks, asked about by name): an ordered item's number
 * is **counted on** (`1. ` → `2. `), and Enter on an **empty item leaves the
 * list** instead of continuing it forever. Everything else is the raw door's
 * own reading, carried over: indentation is preserved, the caret's line *up
 * to the caret* is what continues, and a line that is not a list is the
 * browser's.
 */
import { indent_selection } from "./editor.js"

/** What each opening key closes with — the same key, except the three pairs */
const CLOSER = new Map([
	["*", "*"],
	["_", "_"],
	['"', '"'],
	["`", "`"],
	["'", "'"],
	["[", "]"],
	["(", ")"],
	["{", "}"],
	["<", ">"],
])

/**
 * The two list shapes a line may start with. Each holds the raw door's own
 * regex — its trailing `[ \t]*` is greedy, so a line that is *only* an item
 * is the whole match — and the prefix an Enter on it writes after the
 * newline: the bullet repeats, and the number **counts on** (see `keypress`).
 */
const LISTS = [
	{
		re: /^([ \t]*)\- ((?:\[[ \-x]\])?[ \t]*)/,
		repeat: (m) => `- ${m[2]}`,
	},
	{
		re: /^([ \t]*)(\d+)\. ((?:\[[ \-x]\])?[ \t]*)/,
		repeat: (m) => `${Number(m[2]) + 1}. ${m[3]}`,
	},
]

/**
 * The list item `text` starts with, or `null`. Answers the whole match (the
 * line itself when the line is only its item), the indent it starts at, and
 * `prefix`: what an Enter on it writes after the newline, indent and all.
 */
const list_item = (text) => {
	for (const { re, repeat } of LISTS) {
		const got = text.match(re)
		if (got) return { match: got[0], indent: got[1], prefix: `${got[1]}${repeat(got)}` }
	}
	return null
}

/**
 * **What Tab does.** At a bare caret it inserts a tab and leaves the caret
 * after it; over a selection, or with Shift, whole lines step in or out
 * (`./editor.js`'s `indent_selection`, the block coming back selected so the
 * next Tab moves the same lines again). Always answers — Tab is never the
 * browser's.
 */
export const tab = (v, [s0, s1], { outdent = false } = {}) => {
	if (s1 > s0 || outdent) return indent_selection(v, [s0, s1], { outdent })
	const next = v.slice(0, s0) + "\t" + v.slice(s0)
	return [next, [s0 + 1, s1 + 1]]
}

/**
 * **What a printable key does to the value.** A selection wraps in the pair
 * its opening key names and stays selected inside; a key that opens nothing
 * leaves a selection to the browser. With no selection, Enter is the list
 * rule:
 *
 * - **A line that is only its item is an empty item, and Enter leaves the
 *   list**: the marker (and its checkbox) goes and the line is left bare —
 *   the line's own indentation stays, and no line is added, because leaving
 *   a list is not another item. The indent stays because this is a **line
 *   rule**: it never looks at the list's other items, so it cannot know the
 *   parent's indent to outdent to, and keeping the line's column is the same
 *   promise the number rule below makes. One step: the marker, never two.
 * - **Otherwise the item continues**, the bullet repeated and the ordered
 *   number **counted on from the line's own** (`1. ` → `2. `, `1. [x] ` →
 *   `2. [x] `), not from the list's first item — again because this is a line
 *   rule with no look-up, and it is what the editors a person knows do
 *   (markdown's own, Google Docs).
 *
 * Any other key, and any other line, is the browser's: `null`.
 */
export const keypress = (v, [s0, s1], key) => {
	if (s1 > s0) {
		const closer = CLOSER.get(key)
		if (closer === undefined) return null
		const next = v.slice(0, s0) + key + v.slice(s0, s1) + closer + v.slice(s1)
		return [next, [s0 + 1, s1 + 1]]
	}
	if (key !== "Enter") return null
	const start = v.lastIndexOf("\n", s0 - 1) + 1
	let end = v.indexOf("\n", start)
	if (end === -1) end = v.length
	const line = v.slice(start, end)
	// **Leaving the list**: the caret's line is only its item, whitespace
	// aside. The marker goes, the line's indent stays, and the caret sits
	// where the marker was — on the now-bare line.
	const held = list_item(line)
	if (held && held.match === line) {
		const caret = start + held.indent.length
		return [v.slice(0, start + held.indent.length) + v.slice(end), [caret, caret]]
	}
	// The line *up to the caret* is what continues — the raw door's own
	// reading, where a caret mid-item continues what is before it.
	const item = list_item(v.slice(start, s0))
	if (!item) return null
	const insert = "\n" + item.prefix
	const next = v.slice(0, s0) + insert + v.slice(s0)
	return [next, [s0 + insert.length, s0 + insert.length]]
}
