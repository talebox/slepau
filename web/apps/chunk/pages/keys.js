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
 * The quirks are the raw door's own, now the field door's too — the current
 * truth, not bugs: **a number is not incremented** (`1. ` stays `1. `), **an
 * empty item keeps continuing** (there is no auto-exit), and indentation is
 * preserved.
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

/** The two list shapes the caret's line is matched against, prefix and all */
const LISTS = [
	/^[ \t]*\- (?:\[[ \-x]\])?[ \t]*/,
	/^[ \t]*\d+\. (?:\[[ \-x]\])?[ \t]*/,
]

/** The prefix an Enter should repeat, or `null` for a line that is not a list */
const list_prefix = (line) => {
	for (const re of LISTS) {
		const got = line.match(re)
		if (got) return got[0]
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
 * leaves a selection to the browser. With no selection, Enter repeats the
 * list prefix of the line the caret is in — so a bullet's next line is one —
 * and any other key is the browser's. `null` is that answer.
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
	const prefix = list_prefix(v.slice(start, s0))
	if (prefix === null) return null
	const insert = "\n" + prefix
	const next = v.slice(0, s0) + insert + v.slice(s0)
	return [next, [s0 + insert.length, s0 + insert.length]]
}
